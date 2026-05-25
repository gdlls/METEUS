# Private Git Setup

This repository should stay private because it contains server-specific game logic, maps, balancing, and future proxy/security code.

## First-time setup

1. Create a private empty repository on GitHub or GitLab.
2. Do not initialize it with a README, `.gitignore`, or license.
3. Copy the HTTPS or SSH remote URL.
4. Run one of these commands from this folder:

```powershell
git remote add origin <PRIVATE_REPOSITORY_URL>
git branch -M main
git push -u origin main
```

If a wrong remote was added:

```powershell
git remote set-url origin <PRIVATE_REPOSITORY_URL>
```

## What should not be committed

`config.yml`, database files, logs, build output, and local editor state are ignored. Keep secrets such as Velocity forwarding secrets, TCPShield allowlist settings, database credentials, and deployment keys outside Git.

## Normal workflow

```powershell
git status
git add .
git commit -m "Describe the change"
git push
```

Before risky proxy or protocol changes, make a branch:

```powershell
git switch -c proxy-foundation
```
