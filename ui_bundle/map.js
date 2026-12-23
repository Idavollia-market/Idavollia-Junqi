/** 舆图印刷层。棋位、连线与交互共享同一坐标变换，原始格号不变。 */
'use strict'

function chart(board, four, side) {
  const width = four ? 1060 : 540
  const height = four ? 1060 : 874
  // 南、西、北、东各旋转至下方。二人局红军在原图北侧。
  const turns = four ? (4 - (side ?? 0)) % 4 : side === 0 ? 2 : 0
  const points = new Map()
  for (const cell of board.cells) {
    let x = cell.x - (board.w - 1) / 2
    let y = cell.y - (board.h - 1) / 2
    for (let i = 0; i < turns; ++i) [x,y] = [-y,x]
    points.set(cell.i, {
      x: width/2 + x * (four ? 60 : 100),
      y: height/2 + (four ? y * 60 : y * 69 + Math.sign(y) * 22)
    })
  }
  return {width,height,points,turns}
}

function printMap(root, board, geo, four) {
  const {width,height,points} = geo
  const svg = document.createElementNS('http://www.w3.org/2000/svg','svg')
  svg.setAttribute('viewBox', [0,0,width,height].join(' '))
  svg.setAttribute('aria-hidden','true')
  svg.setAttribute('class','map')
  const rails = new Set(board.rails.map(([a,b]) => Math.min(a,b)+'/'+Math.max(a,b)))
  const road = []
  const track = []
  const bridges = []
  for(const [a,b] of board.roads) {
    if(rails.has(Math.min(a,b)+'/'+Math.max(a,b))) continue
    const p = points.get(a), q = points.get(b)
    road.push('M'+p.x+' '+p.y+' L'+q.x+' '+q.y)
  }
  for(const [a,b] of board.rails) {
    const p = points.get(a), q = points.get(b)
    let path = 'M'+p.x+' '+p.y
    if (four && p.x !== q.x && p.y !== q.y) {
      // 取靠外的控制点，避免弯轨与中心道路重合。
      const x = Math.abs(p.x-width/2) > Math.abs(q.x-width/2) ? p.x : q.x
      const y = Math.abs(p.y-height/2) > Math.abs(q.y-height/2) ? p.y : q.y
      path += ' Q'+x+' '+y+' '+q.x+' '+q.y
    } else {
      path += ' L'+q.x+' '+q.y
    }
    track.push(path)
    if (!four && (p.y-height/2)*(q.y-height/2)<0) bridges.push(p.x)
  }
  const ink = '#493320'
  const scale = four ? .82 : 1
  // 只插入本地矢量图形与数值坐标。所有玩家文本走 textContent。
  const line = (d,stroke,w,dash='') =>
    `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${w*scale}" stroke-dasharray="${dash||'none'}"/>`
  let art = '<rect x="9" y="9" width="'+(width-18)+'" height="'+(height-18)+'" rx="3" fill="none" stroke="#77522b" stroke-width="1.5"/>'
  if (!four) {
    const river = 'M-12 438 Q25 422 60 434 T132 436 T204 439 T276 434 T348 433 T420 439 T492 436 T564 435'
    art += line(river,'#594b36',21)+line(river,'#e6d1a9',19)+line(river,'#617e82',15)+line(river,'#9db5b2',12)+line(river,'#c4d0bb',1.6,'12 4 3 5')
    for (const x of bridges) {
      art += `<g transform="translate(${x} 437)" stroke="${ink}" stroke-width="2" fill="#aa7545">
        <path d="M-12 -24H12V24H-12Z"/>
        <path d="M-16 -24H16V-20H-16Z M-16 20H16V24H-16Z"/>
        <path d="M-12 -20L12 20M12 -20L-12 20M-12 0H12"/>
      </g>`
    }
  }
  const routes = road.join(' '), tracks = track.join(' ')
  art += line(routes,'#634629',3.4)+line(routes,'#e8d5a8',1)
  art += line(tracks,ink,7)+line(tracks,'#efd9ac',4)+line(tracks,ink,10,'1.8 4.2')
  for (const cell of board.cells) {
    const {x,y} = points.get(cell.i)
    art += `<g transform="translate(${x} ${y}) scale(${scale})" stroke="${ink}" stroke-width="1.8" fill="#ecd4a7" stroke-linejoin="round">`
    if (cell.k === 1) {
      art += `<circle r="24"/><circle r="21" stroke-width=".7" fill="none"/>
        <path d="M-17 10L-6 -12L6 -9L17 9L-3 12Z" fill="#b69060"/>
        <path d="M-17 10L-6 -12L3 10Z M-6 -12L-7 9" fill="#ffe7b8"/>
        <path d="M-10 10L-6 -7L-3 10Z" fill="${ink}"/>
        <path d="M-2 -10L7 10M2 -10L11 9M6 -8L14 8M-13 14H10" stroke-width=".9"/>`
    } else if (cell.k === 2) {
      art += `<path d="M-28 -16H28V11L0 21L-28 11Z" fill="#b68042"/>
        <path d="M-17 10V-10H-12V-5H-8V-10H-4V-3H4V-10H8V-5H12V-10H17V10H4V5A4 4 0 0 0 -4 5V10Z" fill="#ffebbe"/>`
    } else {
      art += `<rect x="-14" y="-10" width="28" height="20" rx="3"/>
        <rect x="-10" y="-6" width="20" height="12" rx="1" fill="none" stroke-width=".8"/>`
    }
    art += '</g>'
  }
  svg.innerHTML = art
  root.append(svg)
}
