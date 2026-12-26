// every NPC of the main lobby and of every game lobby, clicked by a player who walked there
const { join, sleep, plain } = require('../lib')
const L = {
  'lobby-1': ['배드워즈', '스카이워즈', '빌드 배틀', 'TNT 런', 'PvP', '더 브릿지', '치장'],
  bwlobby: ['퀘스트 & 도전', '듀오', '1v1', '솔로', '4v4v4v4', '3v3v3v3', '메인 로비'],
  'skywars-lobby': ['솔로', '팀 (2인)', '치장품', '메인 로비'],
  'bridge-lobby': ['1v1', '2v2', '4v4', '메인 로비', '무한 파쿠르'],
  'tntrun-lobby': ['TNT 런', '메인 로비', '무한 파쿠르'],
  'buildbattle-lobby': ['메인 로비', '솔로', '건축 맞히기', '듀오'],
  pvp_lobby: ['난투장', '랭크전', 'POT', '수중전', '연습장', '내 전적'],
}
;(async () => {
  for (const v of process.argv[2].split(',')) {
    const p = await join('Np' + v.replace(/\./g, ''), v)
    await sleep(1200)
    for (const [srv, ns] of Object.entries(L)) {
      if (process.argv[3] && !process.argv[3].includes(srv)) continue
      for (const n of ns) {
        try {
          p.cmd('server ' + srv)
          await sleep(1600)
          if (p.bot.currentWindow) {
            if (/규칙/.test(p.window().title)) {
              await p.bot.clickWindow(11, 0, 0).catch(() => {})
              await sleep(400)
              p.cmd('server ' + srv)
              await sleep(1500)
            } else p.bot.closeWindow(p.bot.currentWindow)
          }
          await p.until(
            () => {
              try {
                return p.npc(n)
              } catch {}
            },
            4000,
            'npc ' + n,
          )
          const c = p.chat.length,
            l = p.counts.login,
            sb = p.setbacks.length,
            s0 = p.sidebar()[1]
          const d = await p.goClick(n, process.env.LEFT === '1')
          const sb2 = p.setbacks.length
          await sleep(1500)
          const w = p.window()
          console.log(
            v,
            srv,
            '[' + n + ']',
            'gap',
            d.toFixed(1),
            'setback',
            sb2 - sb,
            w
              ? `WINDOW ${w.title}: ${w.items
                  .filter((i) => i.name?.trim() && !/pane/.test(i.id))
                  .map((i) => i.name)
                  .slice(0, 8)
                  .join(', ')}`
              : '',
            p.counts.login > l
              ? `SERVER → ${p.sidebar()[0]} / ${p.sidebar()[1]} ${p.bot.entity.position.floored()} ${p.bot.game.gameMode}`
              : '',
            '|',
            p.chat
              .slice(c)
              .map((x) => x.replace(/\n/g, '⏎'))
              .join(' ⏎ ')
              .slice(0, 300),
          )
          if (w) p.bot.closeWindow(p.bot.currentWindow)
          if (p.counts.login > l) {
            p.cmd('leave')
            await sleep(1200)
          }
        } catch (e) {
          console.log(v, srv, n, 'FAIL', e.message)
          if (p.ended) break
        }
      }
    }
    console.log(v, 'errors', p.errors)
    p.leave()
  }
  process.exit()
})()
