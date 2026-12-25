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
let setup = null
const undo = byId('undo')
let flips = new Set()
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
    if (setup && state.action_type === 'ready' && state.ready) {
      setup.accepted = data?.formation ?? setup.initial
    }
    draft = state.action_type === 'march' ? [data?.from,data?.to]
      : state.action_type === 'flip' ? [data?.cell]
      : null
    mark()
  },
  onResult(result) {
    if (result.command === 'action_update' && setup) {
      // 宿主替换旧草稿也会回发撤销通知，只有当前请求可以撤回预览。
      if (result.request_id !== setup.request || result.ok) return
      setup.request = null
      setup.history = []
      showFormation(result.error === '已取消' ? setup.initial : setup.accepted)
      if (result.error === '已取消') return
    }
    if (result.ok) return
    draft = null
    mark()
    byId('status').textContent = result.error || '操作未完成'
  }
})

function color(side) {
  return (pub.four ? ['red','green','blue','gold'] : ['red','blue'])[side]
}

// 首枚工兵翻出前用座位标明轮次，定色后按红蓝军显示。
function forceName(i) {
  return pub.flip && pub.red_seat == null ? view.players[i].seat_no+' 号位' : pub.side_lexicon[i]
}

function renderForces() {
  const bar = byId('forces')
  bar.replaceChildren()
  bar.hidden = view.phase === 'deploy'
  if (bar.hidden) return

  const counts = pub.side_lexicon.map(() => 0)
  for (const piece of pub.pieces) if (piece.s != null) counts[piece.s]++
  const pending = pub.flip && pub.red_seat == null
  pub.side_lexicon.forEach((_, i) => {
    const name = forceName(i)
    const player = view.players[pub.red_seat === 1 ? 1-i : i]
    const row = document.createElement('li')
    row.className = pending ? 'neutral' : color(i)
    const active = view.phase === 'play' && pub.turn === i
    if (active) row.setAttribute('aria-current', 'true')
    const ally = pub.four && me != null && (me + 2) % 4 === i
    const role = me === i ? '我' : ally ? '盟' : ''
    const out = !pub.alive[i]
    const exposed = !out && !pub.flip && pub.flag_shown[i]
    const status = out ? '出局' : pending ? '待定色'
      : pub.flip ? '明子 '+counts[i]+' · 雷 '+pub.mines_left[i] : counts[i] + ' 枚'
    const details = [name, player.display_name, role === '我' ? '我方' : ally ? '盟方' : '',
      active && '行棋中', out || pub.flip ? status : '在场 ' + status + '，离场 ' + (25 - counts[i]) + ' 枚',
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
  const name = visible ? color(piece.s)+'-'+ranks[piece.k] : pub.flip ? 'back-gold' : 'back-'+color(piece.s)
  img.src = './pieces/'+name+'.webp'
  img.alt = pub.flip && !visible ? '未翻棋子' : pub.side_lexicon[piece.s]+' '+(visible ? pub.rank_lexicon[piece.k] : '暗子')
  img.draggable = false
  return img
}

function hint() {
  if(view.phase === 'over') return '对局结束'
  if(view.phase === 'deploy') {
    if(watching) return '只读 · 各方同时布阵'
    if(pub.ready[me]) return '阵型已锁定，等待其他玩家确认'
  }
  const turn = view.phase === 'play' ? forceName(pub.turn)+(pub.flip && pub.red_seat == null?'翻棋':'行棋') : ''
  if(watching) return '只读 · '+turn
  if(busy) return '等待操作完成…'
  if(selected !== null) {
    const label = cells.get(selected).querySelector('img')?.alt || ''
    if (setup) return label+' · 再选一枚己方棋子对调'
    const targets = moves.get(selected) || []
    const attacks = pub.pieces.filter(p => targets.includes(p.c)).length
    const piece = pub.pieces.find(p => p.c === selected)
    const rail = pub.board.cells[selected]?.r
    const route = rail ? (piece?.v && ranks[piece.k] === 'eng' ? '工兵可沿空轨转弯' : '沿铁路线行进，不可越子') : '公路一步'
    return label+' · 绿点可走 '+(targets.length-attacks)+'，红框可攻 '+attacks+' · '+route
  }
  if(draft?.every(n => cells.has(n))) return '已选格 '+draft.join(' → ')+'，请在底部确认'
  if(flips.size) return moves.size ? '点扣子翻棋，或选择己方明子走棋' :
    pub.red_seat == null ? '点一枚扣子，先翻出工兵者执该颜色' : '请翻开一枚扣子'
  if(setup) return setup.history.length
    ? '已调整 '+setup.history.length+' 次，可继续交换或在底部确认布阵'
    : '拖动或点选两枚己方棋子交换，最后统一确认'
  if(moves.size) return '选择一枚己方棋子，再点落点'
  if(view.allowed_actions?.some(a => a.action_type === 'ready')) return '请在底部宣布布阵完毕'
  return (me == null ? '观战中' : '等待')+' · '+turn
}

function mark() {
  const dests = moves.get(selected)
  for(const [id,btn] of cells) {
    const target = !!dests?.includes(id)
    const active = id === selected
    btn.classList.toggle('chosen',active)
    const rail = target && pub.board.cells[selected]?.r && pub.board.cells[id]?.r
    btn.classList.toggle('rail-target',!!rail)
    btn.classList.toggle('dest',target)
    btn.classList.toggle('pending',selected === null && !!draft?.includes(id))
    btn.classList.toggle('available',!busy && (flips.has(id) || moves.has(id) || setup?.ranks.has(id) || target))
    btn.setAttribute('aria-pressed',String(active))
  }
  undo.hidden = !setup
  undo.disabled = busy || !setup?.history.length
  const prefix = view.phase === 'deploy' && me != null ? pub.side_lexicon[me]+' · ' : ''
  byId('hint').textContent = prefix + hint()
}

// 仅用本席已公开的布阵棋子和格位预检，最终结果由规则校验。
function invalidSwap(a,b) {
  for (const [from,to] of [[a,b],[b,a]]) {
    const rank = setup.ranks.get(from)
    const cell = pub.board.cells.find(c => c.i === to)
    if (!cell || rank == null || !setup.ranks.has(to)) return '请选择两枚本方棋子'
    if (rank === 0 && cell.k !== 2) return '军旗必须放在大本营'
    if (rank === 1 && cell.lr > 1) return '地雷只能放在最后两排'
    if (rank === 2 && cell.lr === 5) return '炸弹不能放在第一排'
  }
  return ''
}

// 始终按格号升序保存完整阵型。面板仅预填 ready，确认由宿主负责。
function showFormation(values) {
  setup.ids.forEach((id,i) => {
    const k = values[i]
    if(setup.ranks.get(id) === k) return
    setup.ranks.set(id,k)
    const btn = cells.get(id)
    const img = pieceImage({s:me,k,v:true})
    btn.querySelector('img').replaceWith(img)
    btn.title = '格 '+id+' · '+['兵站','行营','大本营'][pub.board.cells[id].k]+' · '+img.alt
    btn.setAttribute('aria-label',btn.title)
  })
  selected = null
  mark()
}

function preview(values, reverting=false) {
  const changed = values.some((v,i) => v !== setup.initial[i])
  const request = actions.update('ready',changed ? {formation:values} : {})
  if(!request) return
  setup.request = request
  if(reverting) setup.history.pop()
  else setup.history.push([...setup.ranks.values()])
  byId('status').textContent = ''
  showFormation(values)
}

function exchange(a,b) {
  if(!setup || busy || watching || a===b) return
  const reason = invalidSwap(a,b)
  if(reason) { byId('status').textContent = reason; return }
  const next = [...setup.ranks.values()]
  const i = setup.ids.indexOf(a), j = setup.ids.indexOf(b)
  if(next[i] === next[j]) { selected = null; mark(); return }
  ;[next[i],next[j]] = [next[j],next[i]]
  preview(next)
}

undo.onclick = () => {
  if(!watching && !busy && setup?.history.length) preview(setup.history.at(-1),true)
}

function choose(id) {
  if(watching || busy || !cells.has(id)) return
  byId('status').textContent = ''
  const swap = setup?.ranks.has(id)
  if(flips.has(id)) {
    selected = null
    if(actions.update('flip',{cell:id})) draft = [id]
  } else if(selected === id) selected = null
  else if(selected !== null && (swap || moves.get(selected)?.includes(id))) {
    if(swap) return exchange(selected,id)
    const sent = actions.update('march',{from:selected,to:id})
    if (sent) draft = [selected,id]
    selected = null
  } else selected = swap || moves.has(id) ? id : null
  mark()
}

const drag = bindDeploymentDrag(root, {
  enabled: () => !!setup && !busy && !watching,
  check: invalidSwap,
  drop: exchange,
  status: byId('status')
})

function render(readOnly, keepSelection) {
  stage.hidden = false
  stage.classList.toggle('four',pub.four)
  byId('mode').textContent = pub.four ? '四国军棋' : pub.flip ? '二人翻棋' : '二人暗棋'
  byId('phase').textContent = view.phase === 'deploy'
    ? '布阵 '+pub.ready.filter(Boolean).length+'/'+pub.ready.length
    : view.phase === 'play' ? '第 '+pub.ply+' 手' : '终局'
  renderForces()
  const waiting = view.phase === 'deploy' && pub.ready.some(Boolean)
    ? pub.side_lexicon.filter((_, i) => !pub.ready[i]) : []
  byId('summary').textContent = waiting.length ? '待确认 · '+waiting.join('、') : pub.summary
  byId('status').textContent = ''
  const allowed = readOnly ? [] : view.allowed_actions || []
  const schema = type => allowed.find(a => a.action_type===type)?.payload_schema
  flips = new Set(schema('flip')?.properties.cell.enum)
  if(keepSelection && setup && schema('ready')) {
    mark()
    return
  }
  drag.cancel()
  setup = null
  if(view.phase === 'deploy' && schema('ready') && me != null) {
    const own = [...view.private_state.pieces].sort((a,b) => a.c-b.c)
    const initial = own.map(p=>p.k)
    setup = {ids:own.map(p=>p.c),ranks:new Map(own.map(p=>[p.c,p.k])),
      initial, accepted:initial, history:[], request:null}
  }
  moves = new Map((schema('march')?.oneOf || []).map(b => [b.properties.from.const,b.properties.to.enum]))
  geo = chart(pub.board,pub.four,pub.flip ? view.private_state?.seat : me)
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
    if(setup?.ranks.has(cell.i)) btn.classList.add('draggable')
    btn.addEventListener('click',event => {
      if(!drag.suppressClick(event)) choose(cell.i)
    })
    cells.set(cell.i,btn)
    root.append(btn)
  }
  if(!keepSelection) {
    selected = draft = null
    busy = false
  }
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
    me===(next.private_state?.side ?? next.private_state?.seat) && pub.mode===next.public_state.mode
  const move = data.presentation?.cues?.find(c=>c.kind==='move')
  if (!same || next.phase==='deploy' || next.public_state.ply!==pub.ply) lastMove = []
  if (move) lastMove = [Number(move.from?.id),Number(move.to?.id)]
  previous = same && view.phase==='play' && pub.ply+1===next.public_state.ply ? cells : null
  scheduler.preempt()
  if(!same || (view.phase!=='deploy' && next.phase==='deploy')) scheduler.resetHistory()
  // 他人确认或调阵导致视图刷新时，保留本席已点选的第一枚棋子和草稿。
  const keepSelection = same && !watching && !data.read_only &&
    view.phase === 'deploy' && next.phase === 'deploy' && view.phase_seq === next.phase_seq &&
    !next.private_state.ready && !view.private_state.ready &&
    JSON.stringify(view.private_state.pieces) === JSON.stringify(next.private_state.pieces)
  view = next
  pub = view.public_state
  me = view.private_state?.side ?? view.private_state?.seat
  speed = data.speed > 0 ? data.speed : 1
  watching = data.read_only === true || me == null
  render(watching, keepSelection)
  reportHeight()
  scheduler.setSpeed(speed)
  scheduler.schedule(data.presentation)
})
new ResizeObserver(() => {
  reportHeight()
}).observe(stage)
parent.postMessage({type:'ready'},'*')
