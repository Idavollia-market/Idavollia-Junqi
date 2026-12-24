/** 布阵指针交互。拖动期间只显示棋子副本，松手后才更新草稿。 */
'use strict'

function bindDeploymentDrag(board, {enabled, check, drop, status}) {
  let active, moved = false

  function cancel() {
    if(!active) return
    const {source, target, ghost, pointer} = active
    active = null
    source.classList.remove('dragging')
    target?.classList.remove('drop-ok','drop-no')
    ghost?.remove()
    if(source.hasPointerCapture(pointer)) source.releasePointerCapture(pointer)
  }

  board.addEventListener('pointerdown', e => {
    if(!e.isPrimary || e.button !== 0 || active) return
    moved = false
    const source = e.target.closest('.draggable')
    if(!source || !enabled()) return
    source.setPointerCapture(e.pointerId)
    active = {source, pointer:e.pointerId, from:Number(source.dataset.cell),
      x:e.clientX, y:e.clientY}
    status.textContent = ''
  })

  function track(e) {
    if(!active || e.pointerId !== active.pointer) return
    if(!enabled()) return cancel()
    const {source, from, x, y} = active
    if(!active.ghost) {
      if(Math.hypot(e.clientX-x, e.clientY-y) < 6) return
      moved = true
      const img = source.querySelector('img')
      const copy = img.cloneNode()
      copy.alt = ''
      copy.className = 'drag-piece'
      copy.style.width = img.getBoundingClientRect().width+'px'
      document.body.append(copy)
      active.ghost = copy
      source.classList.add('dragging')
    }
    active.ghost.style.left = e.clientX+'px'
    active.ghost.style.top = e.clientY+'px'
    const target = document.elementFromPoint(e.clientX,e.clientY)?.closest('.cell')
    if(active.target === target) return
    active.target?.classList.remove('drop-ok','drop-no')
    active.target = target
    if(target && target !== source) {
      target.classList.add(check(from,Number(target.dataset.cell)) ? 'drop-no' : 'drop-ok')
    }
  }
  board.addEventListener('pointermove',track)
  board.addEventListener('pointerup', e => {
    if(!active || e.pointerId !== active.pointer) return
    track(e)
    if(!active) return
    const {target, from} = active
    cancel()
    if(moved && target) drop(from,Number(target.dataset.cell))
  })
  for(const type of ['pointercancel','lostpointercapture']) {
    board.addEventListener(type,e => {
      if(active?.pointer === e.pointerId) cancel()
    })
  }
  window.addEventListener('blur',cancel)
  window.addEventListener('keydown',e => { if(e.key === 'Escape') cancel() })
  // 拖动后浏览器可能补发 click。键盘触发的点击仍然有效。
  return {cancel, suppressClick:e => moved && e.detail > 0}
}
