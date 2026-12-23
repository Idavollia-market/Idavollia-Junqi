// 开发时在插件根目录运行 node src/art.cjs，需 Playwright、Chromium 和楷体。生成两套同源贴图。
const { chromium } = require('playwright')
const fs = require('node:fs')

function paint() {
  const ranks = {flag:'军旗',mine:'地雷',bomb:'炸弹',eng:'工兵',plt:'排长',cmp:'连长',btn:'营长',reg:'团长',brg:'旅长',div:'师长',army:'军长',cmd:'司令'}
  const colors = {
    red:['#bf4131','#942019','#71100c','#370807'],
    blue:['#435e7b','#203957','#112039','#090f1d'],
    green:['#40856a','#126049','#063d31','#021f19'],
    gold:['#e29a33','#b4630d','#874006','#482207']
  }
  const canvas = document.createElement('canvas')
  const ctx = canvas.getContext('2d')
  const out = {}
  let seed = 152
  const rand = () => ((seed = Math.imul(seed,1664525) + 1013904223 >>> 0) / 4294967296)
  function gradient(...stops) {
    const g = ctx.createLinearGradient(0,0,18,174)
    stops.forEach((c,i) => g.addColorStop(i/(stops.length-1),c))
    return g
  }
  function rect(x,y,w,h,r,color) {
    ctx.beginPath()
    ctx.roundRect(x,y,w,h,r)
    ctx.fillStyle = color
    ctx.fill()
  }
  function grain(w,h,count) {
    for(let i=0;i<count;i++){
      ctx.fillStyle = rand()>.5?'#ffdbaf0a':'#1c05040d'
      rect(rand()*w-12,rand()*h,rand()*27,rand()*.8,0,ctx.fillStyle)
    }
  }
  canvas.width=512
  canvas.height=128
  rect(0,0,512,128,0,'#5a3221')
  grain(512,128,4600)
  for(let i=0;i<400;i++) {
    const y=rand()*130
    ctx.strokeStyle = rand()>.5?'#280d072c':'#ffba731c'
    ctx.lineWidth = rand()*1.6
    ctx.beginPath()
    ctx.moveTo(0,y)
    ctx.bezierCurveTo(140,y+rand()*9,350,y-rand()*9,512,y)
    ctx.stroke()
  }
  out.walnut=canvas.toDataURL('image/webp',.95)
  canvas.width=336
  canvas.height=208
  const brass=gradient('#fff0ab','#e0ac55','#ffe3a0','#c38b36')
  for(const [side,[shine,mid,base,edge]] of Object.entries(colors)) {
    for(const [key,text] of Object.entries({...ranks,back:''})) {
      ctx.clearRect(0,0,336,208)
      rect(2,5,332,202,28,gradient(edge,edge,'#170a05'))
      rect(3,3,330,199,27,gradient(mid,edge,base,edge))
      rect(3,1,330,189,26,gradient('#f7bf89',shine,base,edge))
      rect(7,6,322,178,22,gradient(shine,mid,mid,base))
      rect(11,10,314,169,19,gradient(shine,mid,base))
      ctx.save()
      ctx.clip()
      grain(336,200,6200)
      ctx.restore()
      ctx.lineWidth=2.7
      ctx.strokeStyle=brass
      ctx.stroke(new Path2D('M30 18 H306 Q307 27 315 27 V161 Q307 161 306 170 H30 Q29 161 21 161 V27 Q29 27 30 18 Z'))
      ctx.save()
      ctx.translate(168,94)
      if(text){
        ctx.textAlign='center'
        ctx.font='bold 126px KaiTi, STKaiti, serif'
        const metrics=ctx.measureText(text)
        const y=(metrics.actualBoundingBoxAscent-metrics.actualBoundingBoxDescent)/2
        ctx.lineJoin='round'
        ctx.lineWidth=3
        ctx.strokeStyle=edge
        ctx.strokeText(text,0,y,269)
        ctx.fillStyle='#ffe2a1'
        ctx.fillText(text,0,y+1,269)
        ctx.fillStyle='#fff1cd'
        ctx.fillText(text,0,y-1,269)
      } else {
        ctx.lineWidth=1.5
        for (const r of [40,45]) {
          ctx.beginPath()
          ctx.arc(0,0,r,0,Math.PI*2)
          ctx.stroke()
        }
        for(let i=0;i<8;i++){
          const end=i%2?46:68
          for(const dx of [-12,12]){
            ctx.fillStyle=dx<0?'#ffdf88':'#b97a31'
            ctx.fill(new Path2D('M0 0 L'+dx+' -12 L0 -'+end+'Z'))
          }
          ctx.rotate(Math.PI/4)
        }
      }
      ctx.restore()
      out[text?side+'-'+key:'back-'+side]=canvas.toDataURL('image/webp',.97)
    }
  }
  return out
}

async function build(){
  const browser=await chromium.launch({executablePath:process.env.CHROME_PATH})
  try {
    const page=await browser.newPage()
    const images=await page.evaluate(paint)
    for(const [key,data] of Object.entries(images)){
      const bytes=Buffer.from(data.split(',')[1],'base64')
      if(key==='walnut') fs.writeFileSync('ui_bundle/walnut.webp',bytes)
      else for(const dir of ['assets','ui_bundle/pieces']) fs.writeFileSync(dir+'/'+key+'.webp',bytes)
    }
  } finally { await browser.close() }
}
build()
