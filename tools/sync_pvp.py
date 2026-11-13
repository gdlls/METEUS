"""Follows the PvP plugin upstream (MEPER/weirdhubplugin) into platform/pvp with a three-way merge.

    python tools/sync_pvp.py [--dry-run] [--upstream PATH] [--base COMMIT]

For every file under src/main/java/com/meteus, src/main/resources and src/test/java:
  base   = the file as imported (the commit named "Base commit" in platform/pvp/UPSTREAM.md)
  theirs = the upstream file now
  ours   = platform/pvp now (with the METEUS connection edits)
Unchanged upstream files are skipped; files METEUS never touched take the upstream version; files
both sides changed are merged with `git merge-file` (conflict markers are left for a person to
resolve and listed at the end). New upstream files are added; files removed upstream are listed.
Files METEUS removed on purpose (see SKIP) stay removed. After a sync, build, run the plugin suites
(gradlew :pvp:verifyPlugin), commit, and put that commit in UPSTREAM.md as the new base.
"""
import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PVP = REPO / "platform" / "pvp"
TREES = ("src/main/java/com/meteus", "src/main/resources", "src/test/java")
# Removed or replaced in METEUS on purpose: the network loads the plugin through MeteusCore.
SKIP = {"src/main/java/com/meteus/MeteusLoader.java"}


# Secrets never come into this repository: the MineSkin key line is replaced as at the import.
KEY_LINE = re.compile(rb'^([ \t]*)mineskin-api-key:[ \t]*"[^"]*"[ \t]*(?=\r?$)', re.MULTILINE)


def scrub(rel: str, data: bytes | None) -> bytes | None:
    if data is None or rel != "src/main/resources/config.yml":
        return data
    nl = b"\r\n" if b"\r\n" in data else b"\n"
    return KEY_LINE.sub(lambda m: m.group(1) + b"# METEUS: not kept in the repository; the key is in deploy/secrets/mineskin.key"
                        b" (reissue recommended)" + nl + m.group(1) + b'mineskin-api-key: ""', data)


def lf(data: bytes | None) -> bytes | None:
    return None if data is None else data.replace(b"\r\n", b"\n")


def base_commit() -> str:
    text = (PVP / "UPSTREAM.md").read_text(encoding="utf-8")
    m = re.search(r"Base commit:\s*`?([0-9a-f]{7,40})`?", text)
    if not m:
        raise SystemExit("UPSTREAM.md has no 'Base commit:' line")
    return m.group(1)


def git_show(commit: str, rel: str) -> bytes | None:
    r = subprocess.run(["git", "show", f"{commit}:platform/pvp/{rel}"], cwd=REPO, capture_output=True)
    return r.stdout if r.returncode == 0 else None


def files_under(root: Path) -> set[str]:
    out = set()
    for tree in TREES:
        base = root / tree
        if base.is_dir():
            out.update(p.relative_to(root).as_posix() for p in base.rglob("*") if p.is_file())
    return out


def base_files(commit: str) -> set[str]:
    r = subprocess.run(["git", "ls-tree", "-r", "--name-only", commit, "platform/pvp/"], cwd=REPO,
                       capture_output=True, text=True, check=True)
    names = {line[len("platform/pvp/"):] for line in r.stdout.splitlines()}
    return {n for n in names if n.startswith(TREES)}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--upstream", default=str(REPO.parent / "MEPER" / "weirdhubplugin"))
    ap.add_argument("--base", default=None)
    args = ap.parse_args()
    upstream = Path(args.upstream)
    commit = args.base or base_commit()
    if not upstream.is_dir():
        raise SystemExit(f"upstream not found: {upstream}")

    theirs_files = files_under(upstream)
    base_set = base_files(commit)
    taken, merged, conflicts, added, removed = [], [], [], [], []
    for rel in sorted(theirs_files | base_set):
        if rel in SKIP:
            continue
        theirs_path = upstream / rel
        ours_path = PVP / rel
        # Line endings do not count as changes (git stores LF; some upstream files are CRLF).
        base = lf(git_show(commit, rel)) if rel in base_set else None
        theirs = lf(scrub(rel, theirs_path.read_bytes())) if theirs_path.is_file() else None
        ours = lf(ours_path.read_bytes()) if ours_path.is_file() else None
        if theirs is None:
            if base is not None:
                removed.append(rel)
            continue
        if base is not None and theirs == base:
            continue  # upstream did not change it
        if base is None:
            if ours is None or ours == theirs:
                added.append(rel)
                if not args.dry_run:
                    ours_path.parent.mkdir(parents=True, exist_ok=True)
                    ours_path.write_bytes(theirs)
            else:
                conflicts.append(rel + " (new upstream file differs from a METEUS file of the same name)")
            continue
        if ours == base:
            taken.append(rel)
            if not args.dry_run:
                ours_path.write_bytes(theirs)
            continue
        if ours == theirs:
            continue
        # Both changed: three-way merge.
        with tempfile.TemporaryDirectory() as tmp:
            b = Path(tmp) / "base"
            t = Path(tmp) / "theirs"
            o = Path(tmp) / "ours"
            b.write_bytes(base)
            t.write_bytes(theirs)
            o.write_bytes(ours if ours is not None else b"")
            r = subprocess.run(["git", "merge-file", "-p", "-L", "meteus", "-L", "imported", "-L", "upstream",
                                str(o), str(b), str(t)], capture_output=True)
            if r.returncode < 0 or r.returncode > 127:
                raise SystemExit(f"git merge-file failed on {rel}: {r.stderr.decode(errors='replace')}")
            (conflicts if r.returncode > 0 else merged).append(rel)
            if not args.dry_run:
                ours_path.write_bytes(r.stdout)

    label = "would " if args.dry_run else ""
    for title, items in (("take upstream", taken), ("merge", merged), ("add", added)):
        if items:
            print(f"{label}{title} ({len(items)}):")
            for rel in items:
                print("  " + rel)
    if removed:
        print(f"removed upstream, kept here - check by hand ({len(removed)}):")
        for rel in removed:
            print("  " + rel)
    if conflicts:
        print(f"CONFLICTS ({len(conflicts)}) - resolve the markers by hand:")
        for rel in conflicts:
            print("  " + rel)
    if not (taken or merged or added or removed or conflicts):
        print("platform/pvp is up to date with the upstream plugin")
    return 1 if conflicts else 0


if __name__ == "__main__":
    sys.exit(main())
