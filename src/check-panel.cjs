// 在插件根目录先执行 cargo test export_panel_views -- --ignored，再用 Node 和 Playwright 运行本文件。
const {chromium}=require('playwright')
const assert=require('node:assert/strict')
const fs=require('node:fs')
const views=require('../target/views.json')

async function run(){
  const browser=await chromium.launch({executablePath:process.env.CHROME_PATH})
  try {
    const page=await browser.newPage({viewport:{width:510,height:1050}})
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
      if(old) await old.waitForElementState('hidden')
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
        assert.equal(await bar.locator('small').count(),view.private_state.side==null?0:view.public_state.four?2:1)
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
    await sync('dark-0-1')
    await shot('deploy',510)
    await click(5)
    await click(6)
    const edits=()=>page.evaluate(()=>sent.filter(x=>x.type==='action_update'))
    async function expectEdit(count,payload){
      await page.waitForFunction(n=>sent.filter(x=>x.type==='action_update').length>=n,count)
      assert.deepEqual((await edits())[count-1].payload,payload)
    }
    await expectEdit(1,{a:5,b:6})
    await sync('dark-2-1')
    await click(27)
    assert.equal(await frame.locator('.dest').count(),3)
    await shot('attack',375)
    await click(32)
    await expectEdit(2,{from:27,to:32})
    await sync('dark-3-1',false,{batch_id:'1',cues:[{kind:'move',from:{kind:'custom',id:'5'},to:{kind:'custom',id:'11'}}]})
    assert.equal(await frame.locator('.arrival[data-cell="11"]').count(),1)
    await page.waitForTimeout(460)
    assert.equal(await frame.locator('.ghost').count(),0)
    await sync('dark-2-1',true)
    assert.match(await frame.locator('#hint').innerText(),/只读/)
    await click(5)
    await click(11)
    assert.equal((await edits()).length,2)
    await sync('open-2-2')
    assert.doesNotMatch(await frame.locator('#forces').innerText(),/亮旗/)
    await shot('open',420)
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
    await click(57)
    await shot('four-move',410)
    await frame.locator('#zoom').click()
    await click(124)
    await expectEdit(3,{from:57,to:124})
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
    console.log('通过布阵、行棋、方向、只读、暗棋、明棋、四国与缩放检查')
  } finally { await browser.close() }
}
run()
