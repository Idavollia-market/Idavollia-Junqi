/** 军棋沙盘。只展示当前视角获准的信息，点选只编辑宿主草稿。 */
'use strict'

const byId = id => document.getElementById(id)
const root = byId('board')
const stage = byId('stage')
const zoom = byId('zoom')
const ranks = ['flag','mine','bomb','eng','plt','cmp','btn','reg','brg','div','army','cmd']
let view, pub, me, geo
let cells = new Map()
let moves = new Map()
let swaps = new Set()
let selected = null
let draft = null
let busy = false
let speed = 1
let watching = true
let lastMove = []
let layoutHeightMode = 'auto'

function reportHeight() {
  if (layoutHeightMode !== 'auto' || stage.hidden) return
  const h = Math.ceil(stage.getBoundingClientRect().height + document.body.getBoundingClientRect().top)
  if (Number.isFinite(h) && h > 0) {
    parent.postMessage({ type: 'resize', height: h }, '*')
  }
}

const actions = window.AtpActions.connect({
  onState(state) {
    busy = !watching && state.busy
    const data = state.payload
    draft = state.action_type === 'march' ? [data?.from,data?.to]
      : state.action_type === 'swap' ? [data?.a,data?.b] : null
    mark()
  },
  onResult(result) {
    if (result.ok) return
    draft = null
    mark()
    byId('status').textContent = result.error || '操作未完成'
  }
})

function color(side) {
  return (pub.four ? ['red','green','blue','gold'] : ['red','blue'])[side]
}

function renderForces() {
  const bar = byId('forces')
  bar.replaceChildren()
  bar.hidden = view.phase === 'deploy'
  if (bar.hidden) return

  const counts = pub.side_lexicon.map(() => 0)
  for (const piece of pub.pieces) counts[piece.s]++
  pub.side_lexicon.forEach((name, i) => {
    const row = document.createElement('li')
    row.className = color(i)
    const active = view.phase === 'play' && pub.turn === i
    if (active) row.setAttribute('aria-current', 'true')
    const ally = pub.four && me != null && (me + 2) % 4 === i
    const role = me === i ? '我' : ally ? '盟' : ''
    const out = !pub.alive[i]
    const exposed = !out && !pub.open && pub.flag_shown[i]
    const status = out ? '出局' : counts[i] + ' 枚'
    const details = [name, view.players[i].display_name, role === '我' ? '我方' : ally ? '盟方' : '',
      active && '行棋中', out ? status : '在场 ' + status + '，离场 ' + (25 - counts[i]) + ' 枚',
      exposed && '军旗已公开'].filter(Boolean).join(' · ')
    row.title = details
    row.setAttribute('aria-label', details)
    row.classList.toggle('out', out)
    row.append(name.split('·').pop())
    if (role) {
      const tag = document.createElement('small')
      tag.textContent = role
      row.append(tag)
    }
    const count = document.createElement('b')
    count.textContent = status
    row.append(count)
    if (exposed) row.append('亮旗')
    bar.append(row)
  })
}

function pieceImage(piece) {
  const img = document.createElement('img')
  const visible = piece.v && ranks[piece.k]
  const name = visible ? color(piece.s)+'-'+ranks[piece.k] : 'back-'+color(piece.s)
  img.src = './pieces/'+name+'.webp'
  img.alt = pub.side_lexicon[piece.s]+' '+(visible ? pub.rank_lexicon[piece.k] : '暗子')
  img.draggable = false
  return img
}

function hint() {
  if(view.phase === 'over') return '对局结束'
  if(watching) return '只读 · '+pub.side_lexicon[pub.turn]+(view.phase==='deploy'?'布阵':'行棋')
  if(busy) return '等待操作完成…'
  if(selected !== null) {
    const label = cells.get(selected).querySelector('img')?.alt || ''
    return label+' · '+(swaps.size ? '再选一枚己方棋子对调' : '绿点可走，红框可攻')
  }
  if(draft?.every(n => cells.has(n))) return '已选格 '+draft.join(' → ')+'，请在底部确认'
  if(swaps.size) return '点两枚棋子对调，或在底部确认布阵完毕'
  if(moves.size) return '选择一枚己方棋子，再点落点'
  if(pub.turn === me && view.allowed_actions?.some(a => a.action_type === 'ready')) return '请在底部宣布布阵完毕'
  return (me == null ? '观战中' : '等待')+' · '+pub.side_lexicon[pub.turn]+(view.phase==='deploy'?'布阵':'行棋')
}

function mark() {
  const dests = moves.get(selected)
  for(const [id,btn] of cells) {
    const target = !!dests?.includes(id)
    const active = id === selected
    btn.classList.toggle('chosen',active)
    btn.classList.toggle('dest',target)
    btn.classList.toggle('pending',selected === null && !!draft?.includes(id))
    btn.classList.toggle('available',!busy && (moves.has(id) || swaps.has(id) || target))
    btn.setAttribute('aria-pressed',String(active))
  }
  const prefix = view.phase === 'deploy' && me != null ? pub.side_lexicon[me]+' · ' : ''
  byId('hint').textContent = prefix + hint()
}

function choose(id) {
  if(watching || busy || !cells.has(id)) return
  byId('status').textContent = ''
  const swap = swaps.has(id)
  if(selected === id) selected = null
  else if(selected !== null && (swap || moves.get(selected)?.includes(id))) {
    const sent = swap ? actions.update('swap',{a:selected,b:id}) : actions.update('march',{from:selected,to:id})
    if (sent) draft = [selected,id]
    selected = null
  } else selected = swap || moves.has(id) ? id : null
  mark()
}

function render(readOnly) {
  stage.hidden = false
  stage.classList.toggle('four',pub.four)
  byId('mode').textContent = pub.four ? '四国军棋' : pub.open ? '二人明棋' : '二人暗棋'
  byId('phase').textContent = view.phase === 'deploy' ? '布阵' : view.phase === 'play' ? '第 '+pub.ply+' 手' : '终局'
  renderForces()
  byId('summary').textContent = pub.summary
  byId('status').textContent = ''
  const allowed = readOnly ? [] : view.allowed_actions || []
  const schema = type => allowed.find(a => a.action_type===type)?.payload_schema
  swaps = new Set(schema('swap')?.properties.a.enum)
  moves = new Map((schema('march')?.oneOf || []).map(b => [b.properties.from.const,b.properties.to.enum]))
  geo = chart(pub.board,pub.four,me)
  root.style.aspectRatio = geo.width+' / '+geo.height
  root.replaceChildren()
  printMap(root,pub.board,geo,pub.four)
  cells = new Map()
  const pieces = new Map(pub.pieces.map(p => [p.c,p]))
  for(const cell of pub.board.cells){
    const btn = document.createElement('button')
    btn.type = 'button'
    btn.className = 'cell'
    const p = geo.points.get(cell.i)
    btn.style.left = 100*p.x/geo.width+'%'
    btn.style.top = 100*p.y/geo.height+'%'
    btn.dataset.anchor = 'custom:'+cell.i
    btn.dataset.cell = cell.i
    if(lastMove.includes(cell.i)) btn.classList.add(cell.i===lastMove[0]?'origin':'arrival')
    const piece = pieces.get(cell.i)
    let label = '格 '+cell.i+' · '+['兵站','行营','大本营'][cell.k]
    if(piece){
      const img = pieceImage(piece)
      label += ' · '+img.alt
      btn.classList.add('occupied')
      btn.append(img)
      if (cell.k === 2) {
        const fort = document.createElement('i')
        fort.className = 'fort'
        const dx = p.x - geo.width/2, dy = p.y - geo.height/2
        const angle = Math.abs(dx)>Math.abs(dy) ? Math.sign(dx)*90 : dy>0 ? 180 : 0
        fort.style.setProperty('--angle',angle+'deg')
        if (Math.abs(angle)===90) fort.classList.add('lateral')
        btn.append(fort)
      }
    }
    btn.setAttribute('aria-label',label)
    btn.title = label
    btn.addEventListener('click',() => choose(cell.i))
    cells.set(cell.i,btn)
    root.append(btn)
  }
  selected = draft = null
  busy = false
  mark()
}

// 移动动效复用上一帧同一视角的棋面。跳帧、换座、首次进入直接显示终态。
let previous
function animateMove(from,to) {
  const source = previous?.get(from)?.querySelector('img')
  const target = cells.get(to)
  if(!source || !target) return
  const a = cells.get(from).getBoundingClientRect()
  const b = target.getBoundingClientRect()
  const tile = target.querySelector('img')
  const survives = tile?.src === source.src
  const img = survives ? tile : source.cloneNode()
  if(survives) img.classList.add('flying')
  else {
    img.className = 'ghost'
    img.alt = ''
    target.append(img)
  }
  const offset = (t,h) => 'translate('+((a.x-b.x)*t)+'px,'+((a.y-b.y)*t-h)+'px)'
  const motion = img.animate([
    {transform:offset(1,0)},
    {transform:offset(.55,8)+' scale(1.08)', offset:.42},
    {transform:offset(0,0), offset:.84},
    {opacity:survives?1:0}
  ], {duration:320/speed, easing:'ease-in-out'})
  motion.onfinish = () => survives ? img.classList.remove('flying') : img.remove()
}

const scheduler = window.AtpSandboxMotion.createSandboxMotionScheduler({
  root,
  onGroup({cues}) {
    for(const cue of cues) {
      const to = Number(cue.to?.id)
      if(cue.kind === 'move') animateMove(Number(cue.from?.id),to)
      if(cue.kind === 'highlight') cells.get(to)?.animate([
        {background:'transparent'},{background:'#ffd687bd'},{background:'transparent'}
      ],{duration:330/speed})
    }
  },
  onComplete() {
    root.querySelectorAll('.ghost').forEach(el=>el.remove())
  }
})

zoom.onclick = () => {
  const enlarged = stage.classList.toggle('enlarged')
  zoom.setAttribute('aria-pressed',String(enlarged))
  zoom.textContent = enlarged ? '查看全盘' : '放大棋盘'
  const scroll = byId('scroll')
  scroll.scrollLeft = (scroll.scrollWidth-scroll.clientWidth)/2
}

window.addEventListener('message', ({source,data}) => {
  if(source !== parent || !data) return
  if(data.type === 'layout_mode') {
    const nextMode = data.height === 'allocated' ? 'allocated' : 'auto'
    if (layoutHeightMode !== nextMode) {
      layoutHeightMode = nextMode
      document.documentElement.classList.toggle('allocated', nextMode === 'allocated')
      if (nextMode === 'auto') requestAnimationFrame(reportHeight)
    }
    return
  }
  if(data.type !== 'view_sync' || !data.view?.public_state?.board) return
  const next = data.view
  const same = view && view.room_id===next.room_id && view.viewer_id===next.viewer_id &&
    me===next.private_state?.side && pub.mode===next.public_state.mode
  const move = data.presentation?.cues?.find(c=>c.kind==='move')
  if (!same || next.phase==='deploy' || next.public_state.ply!==pub.ply) lastMove = []
  if (move) lastMove = [Number(move.from?.id),Number(move.to?.id)]
  previous = same && view.phase==='play' && pub.ply+1===next.public_state.ply ? cells : null
  scheduler.preempt()
  if(!same || (view.phase!=='deploy' && next.phase==='deploy')) scheduler.resetHistory()
  view = next
  pub = view.public_state
  me = view.private_state?.side
  speed = data.speed > 0 ? data.speed : 1
  watching = data.read_only === true || me == null
  render(watching)
  reportHeight()
  scheduler.setSpeed(speed)
  scheduler.schedule(data.presentation)
})
new ResizeObserver(() => {
  reportHeight()
}).observe(stage)
parent.postMessage({type:'ready'},'*')
