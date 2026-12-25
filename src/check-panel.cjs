// 在插件根目录先执行 cargo test export_panel_views -- --ignored，再用 Node 和 Playwright 运行本文件。
const {chromium}=require('playwright')
const assert=require('node:assert/strict')
const fs=require('node:fs')
const views=require('../target/views.json')

async function run(){
  const browser=await chromium.launch({executablePath:process.env.CHROME_PATH})
  try {
    const page=await browser.newPage({hasTouch:true,viewport:{width:510,height:1050}})
    const errors=[]
    page.on('pageerror',err=>errors.push(err.message))
    await page.route('https://local.test/**',route=>{
      const path=new URL(route.request().url()).pathname
      if(path==='/') return route.fulfill({contentType:'text/html',body:`<!doctype html>
        <style>body{margin:0}iframe{display:block;border:none;width:100%;height:90vh}</style>
        <script>window.sent=[];onmessage=({data})=>sent.push(data)</script>
        <iframe id="panel" sandbox="allow-scripts" src="/index.html"></iframe>`})
      return route.fulfill({path:'ui_bundle'+path,headers:{
        'Content-Security-Policy':"default-src 'none'; script-src https://local.test/; style-src https://local.test/ 'unsafe-inline'; img-src https://local.test/ data:"
      }})
    })
    await page.goto('https://local.test/')
    await page.waitForFunction(()=>sent.some(x=>x.type==='ready'))
    await page.evaluate(()=>panel.contentWindow.postMessage({type:'layout_mode',height:'allocated'},'*'))
    const frame=page.frames()[1]
    const cells=frame.locator('.cell')
    const click=id=>frame.locator('[data-cell="'+id+'"]').click()
    async function sync(key,read_only=false,presentation=null){
      const view=views[key]
      assert.equal(view.ui_directives[0].root.content.panel_id,'board')
      const old=await cells.first().elementHandle({timeout:500}).catch(()=>null)
      await page.evaluate(data=>panel.contentWindow.postMessage(data,'*'),{type:'view_sync',view,read_only,presentation})
      if(old && key!=='four-1-4') await old.waitForElementState('hidden')
      if(key==='four-1-4') await frame.waitForFunction(()=>document.getElementById('phase').textContent.includes('1/4'))
      await cells.first().waitFor()
      await page.evaluate(data=>panel.contentWindow.postMessage(data,'*'),{
        type:'action_state',expected_phase_seq:view.phase_seq,action_type:null,busy:read_only,ready:false
      })
      await frame.evaluate(()=>Promise.all(Array.from(document.images,i=>i.decode())))
      assert.equal(await cells.count(),view.public_state.board.cells.length)
      assert.equal(await frame.locator('img[src*="back-"]').count(),view.public_state.pieces.filter(p=>!p.v).length)
      const bar=frame.locator('#forces')
      assert.equal(await bar.isVisible(),view.phase!=='deploy')
      assert.equal(await bar.locator('li').count(),view.phase==='deploy'?0:view.players.length)
      assert.equal(await bar.locator('[aria-current]').count(),view.phase==='play'?1:0)
      if(view.phase==='play'){
        const current=bar.locator('li').nth(view.public_state.turn)
        assert.equal(await current.getAttribute('aria-current'),'true')
        assert.equal(await bar.locator('small').count(),(view.private_state.side ?? view.private_state.seat)==null?0:view.public_state.four?2:1)
      }
    }
    async function shot(name,width,height=1200){
      await page.setViewportSize({width,height})
      await page.waitForTimeout(220)
      assert(await frame.evaluate(()=>document.body.scrollWidth<=innerWidth))
      assert(await frame.evaluate(()=>[...document.querySelectorAll('#forces li')].every(el=>el.scrollWidth<=el.clientWidth)))
      await frame.locator('#stage').screenshot({path:'target/output/playwright/'+name+'.png'})
    }
    fs.mkdirSync('target/output/playwright',{recursive:true})
    // 使用沙盒自身的可见高度，检查默认棋盘和提示能否同时完整显示。
    async function checkFit(key,width,height) {
      await page.setViewportSize({width,height})
      await sync(key)
      const box=await frame.evaluate(()=>{
        const bounds=selector=>document.querySelector(selector).getBoundingClientRect()
        return {height:innerHeight,width:bounds('#frame').width,board:bounds('#frame').height,
          top:bounds('header').top,bottom:bounds('footer').bottom,scroll:document.body.scrollHeight-document.body.clientHeight,
          ratio:bounds('#board').width/bounds('#board').height}
      })
      assert(box.bottom<=box.height+1 && box.scroll<=1,JSON.stringify({key,width,height,box}))
      assert(Math.abs(box.ratio-540/874)<.001)
      if(width>=800) {
        assert(box.board>=box.height-(key==='dark-0-1'?81:115),JSON.stringify({key,width,height,box}))
        assert(box.top>=10)
      }
      if(width===805) {
        console.log(key,box)
        await frame.locator('html').screenshot({path:'target/output/playwright/'+key+'-fit.png'})
      }
    }
    for(const [width,height] of [[805,960],[972,893],[1366,768],[1920,1200],[720,900],[600,640],[410,850],[340,630],[320,720]]){
      await checkFit('dark-0-1',width,height)
      await checkFit('flip-3-2',width,height)
    }
    await page.setViewportSize({width:510,height:1050})
    const edits=()=>page.evaluate(()=>sent.filter(x=>x.type==='action_update'))
    async function waitEdit(count){
      await page.waitForFunction(n=>sent.filter(x=>x.type==='action_update').length>=n,count)
      return (await edits())[count-1]
    }
    async function expectEdit(count,payload){
      assert.deepEqual((await waitEdit(count)).payload,payload)
    }
    const target=id=>frame.locator('[data-cell="'+id+'"]')
    const rank=id=>target(id).locator('img').getAttribute('alt')
    async function drag(from,to) {
      await target(from).dragTo(target(to))
    }
    const post=data=>page.evaluate(data=>panel.contentWindow.postMessage(data,'*'),data)
    const accepted=async(edit)=>post({type:'action_state',expected_phase_seq:0,ready:true,
      action_type:'ready',payload:edit.payload,draft_id:edit.request_id,busy:false})
    const replaced=(edit,error='草稿已替换')=>post({type:'action_result',command:'action_update',
      ok:false,request_id:edit.request_id,error})
    await sync('four-0-4')
    assert.equal(await frame.locator('.cell.available').count(),25)
    const team=views['four-0-4'].private_state.pieces
    const first=team.find(p=>p.k===11).c, second=team.find(p=>p.k===10).c
    await drag(first,second)
    assert.match(await rank(first),/军长/)
    const firstEdit=await waitEdit(1)
    assert.equal(firstEdit.action_type,'ready')
    await accepted(firstEdit)
    await click(first)
    await sync('four-1-4')
    assert.equal(await frame.locator('.cell.chosen').count(),1)
    assert.match(await rank(first),/军长/)
    await accepted(firstEdit)
    await click(second)
    assert.match(await rank(first),/司令/)
    await expectEdit(2,{})
    assert.match(await frame.locator('#phase').innerText(),/1\/4/)
    await sync('four-1-1')
    assert.match(await frame.locator('#hint').innerText(),/已锁定/)
    assert.equal(await frame.locator('.cell.available').count(),0)
    assert.equal(await frame.locator('#summary').innerText(),'待确认 · 西·绿军、北·蓝军、东·金军')
    await shot('locked',410)
    await sync('four-1-0',true)
    assert.match(await frame.locator('#hint').innerText(),/只读.*同时布阵/)
    await sync('dark-0-2')
    assert.equal(await frame.locator('.cell.available').count(),25)
    await sync('dark-0-1')
    await shot('deploy',510)
    const original=views['dark-0-1'].private_state.pieces.map(p=>p.k)
    await drag(1,4)
    assert.match(await frame.locator('#status').innerText(),/军旗必须/)
    assert.match(await rank(1),/军旗/)
    await drag(0,25)
    assert.match(await frame.locator('#status').innerText(),/地雷/)
    await drag(5,25)
    assert.match(await frame.locator('#status').innerText(),/炸弹/)
    await drag(5,11)
    await drag(5,31)
    assert.equal((await edits()).length,2)
    await drag(5,7)
    assert.match(await rank(5),/军长/)
    assert.match(await rank(7),/炸弹/)
    assert.equal(await frame.locator('.cell.chosen,.drag-piece').count(),0)
    const one=await waitEdit(3)
    await accepted(one)
    const expected=[...original]
    ;[expected[5],expected[7]]=[expected[7],expected[5]]
    assert.deepEqual(one.payload,{formation:expected})
    await click(5)
    await click(8)
    const two=await waitEdit(4)
    await replaced(one)
    await accepted(two)
    assert.match(await rank(5),/师长/)
    assert.match(await rank(8),/军长/)
    assert.deepEqual(two.payload.formation.slice(5,9),[9,2,2,10])
    assert.equal(await frame.locator('#status').innerText(),'')
    await shot('formation',375)
    const beforeUndo = (await edits()).length
    await frame.locator('#undo').click()
    await expectEdit(beforeUndo+1,one.payload)
    assert.match(await rank(5),/军长/)
    await replaced((await edits()).at(-1),'已取消')
    await frame.waitForFunction(()=>document.getElementById('undo').disabled)
    assert.match(await rank(5),/炸弹/)
    const cdp=await page.context().newCDPSession(page)
    const touch=async(type,id)=>{
      const box=await target(id).boundingBox()
      const touchPoints=type==='touchEnd' ? [] : [{x:box.x+box.width/2,y:box.y+box.height/2}]
      await cdp.send('Input.dispatchTouchEvent',{type,touchPoints})
    }
    await touch('touchStart',5)
    await touch('touchMove',6)
    await touch('touchMove',7)
    await touch('touchEnd',7)
    await frame.waitForFunction(()=>document.querySelector('[data-cell="5"] img').alt.includes('军长'))
    await expectEdit(beforeUndo+2,one.payload)
    assert.equal((await edits()).every(e=>e.action_type==='ready'),true)
    assert.equal(await page.evaluate(()=>sent.some(e=>['action_submit','action_confirm'].includes(e.type))),false)
    const setupEdits=(await edits()).length
    await sync('dark-2-1')
    await click(27)
    assert.equal(await frame.locator('.dest').count(),3)
    assert.match(await frame.locator('#hint').innerText(),/绿点可走 .*红框可攻/)
    await shot('attack',375)
    await click(32)
    await expectEdit(setupEdits+1,{from:27,to:32})
    await sync('dark-3-1',false,{batch_id:'1',cues:[{kind:'move',from:{kind:'custom',id:'5'},to:{kind:'custom',id:'11'}}]})
    assert.equal(await frame.locator('.arrival[data-cell="11"]').count(),1)
    await page.waitForTimeout(460)
    assert.equal(await frame.locator('.ghost').count(),0)
    await sync('dark-2-1',true)
    assert.match(await frame.locator('#hint').innerText(),/只读/)
    await click(5)
    await click(11)
    assert.equal((await edits()).length,setupEdits+1)
    await sync('flip-0-1')
    assert.equal(await frame.locator('img[src*="back-gold"]').count(),50)
    assert.equal(await frame.locator('img[alt="未翻棋子"]').count(),50)
    assert.match(await frame.locator('#forces').innerText(),/待定色/)
    await click(0)
    assert.equal((await waitEdit(setupEdits+2)).action_type,'flip')
    await expectEdit(setupEdits+2,{cell:0})
    await shot('flip-pending',320)
    await sync('flip-1-0',true)
    await click(0)
    assert.equal((await edits()).length,setupEdits+2)
    await sync('flip-2-1')
    assert.match(await frame.locator('#forces .blue').innerText(),/我/)
    assert.match(await frame.locator('#forces .red').getAttribute('title'),/2 号/)
    assert.doesNotMatch(await frame.locator('#forces').innerText(),/亮旗/)
    await sync('flip-3-2')
    await shot('flip',420)
    const branch=views['flip-3-2'].allowed_actions.find(a=>a.action_type==='march').payload_schema.oneOf[0]
    const from=branch.properties.from.const, to=branch.properties.to.enum[0]
    await click(from)
    await click(to)
    await expectEdit(setupEdits+3,{from,to})
    await click(0)
    await expectEdit(setupEdits+4,{cell:0})
    await sync('four-4-0',true)
    assert.match(await frame.locator('#hint').innerText(),/只读/)
    await shot('watch',320)
    for(let i=1;i<=4;i++){
      await sync('four-4-'+i)
      assert(await frame.evaluate(()=>[...document.images].filter(i=>!i.src.includes('back-')).every(i=>parseFloat(i.parentElement.style.top)>50)))
    }
    await sync('four-4-1')
    await shot('laptop',1366,768)
    assert.equal(await frame.locator('#forces').evaluate(el=>el.offsetHeight),28)
    await shot('four',900)
    const priorEdits=(await edits()).length
    await click(57)
    await shot('four-move',410)
    await frame.locator('#zoom').click()
    await click(124)
    await expectEdit(priorEdits+1,{from:57,to:124})
    await page.emulateMedia({reducedMotion:'reduce'})
    await sync('four-5-1',true,{batch_id:'2',cues:[{kind:'move',from:{kind:'custom',id:'35'},to:{kind:'custom',id:'41'}}]})
    assert.equal(await frame.locator('.ghost,.flying').count(),0)
    await sync('dark-2-1',true)
    assert.equal(await frame.locator('.arrival,.origin').count(),0)
    await frame.locator('#zoom').click()
    views.exposed=structuredClone(views['four-4-1'])
    const state=views.exposed.public_state
    state.flag_shown[0]=true
    state.alive[1]=false
    state.pieces=state.pieces.filter(p=>p.s!==1)
    state.pieces.splice(state.pieces.findIndex(p=>p.s===0),1)
    await sync('exposed')
    assert.match(await frame.locator('#forces .red').innerText(),/24 枚\s*亮旗/)
    assert.match(await frame.locator('#forces .green').innerText(),/出局/)
    await shot('exposed',320)
    await shot('exposed-wide',1366,768)
    await shot('landscape',760,412)
    views.end={...views.exposed,phase:'over'}
    await sync('end',true)
    await sync('four-0-1')
    await page.evaluate(()=>{
      window.onmessage=({data})=>{
        if(data.type==='resize') panel.style.height=data.height+'px'
      }
      panel.contentWindow.postMessage({type:'layout_mode',height:'auto'},'*')
    })
    await frame.waitForFunction(()=>innerHeight===Math.ceil(document.querySelector('#stage').getBoundingClientRect().bottom))
    assert.deepEqual(errors,[])
    console.log('通过鼠标和触屏拖放、点选交换、撤销、统一确认、并发布阵、锁定、行棋、方向、只读、暗棋、翻棋、四国与缩放检查')
  } finally { await browser.close() }
}
run()
