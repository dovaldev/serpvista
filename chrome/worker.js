// Automatic reads use dedicated tabs. A toolbar click can supply a matching desktop page.
const host = 'com.dovaldev.serpvista'
const account = 'https://accounts.google.com/AccountChooser?continue=' +
  encodeURIComponent('https://www.google.com/?serpvista=connected')
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
let running = false
let queued
const badge = text => chrome.action.setBadgeText({text})

async function login() {
  const tab = await chrome.tabs.create({url:'about:blank'})
  await chrome.storage.session.set({loginTab:tab.id,loginStarted:Date.now()})
  await chrome.tabs.update(tab.id,{url:account})
}
function sameSearch(raw, expected) {
  if (!raw) return false
  const url = new URL(raw)
  return url.origin === 'https://www.google.com' && url.pathname === '/search' &&
    url.searchParams.get('q') === expected.searchParams.get('q') &&
    (url.searchParams.get('start') || '0') === (expected.searchParams.get('start') || '0') &&
    ['gl','hl'].every(key => !url.searchParams.has(key) ||
      url.searchParams.get(key) === expected.searchParams.get(key))
}
async function scan(task) {
  const url = new URL(task.url)
  const {accountSlot} = await chrome.storage.session.get('accountSlot')
  if (/^\d{1,3}$/.test(accountSlot)) url.searchParams.set('authuser',accountSlot)
  if (!sameSearch(task.url,url) || !url.searchParams.get('q')) throw Error('Invalid job')
  const tab = await chrome.tabs.create({active:false,url:'about:blank'})
  const tabId = tab.id
  let challenge = false
  const rule = {id:1,priority:1,condition:{
    tabIds:[tabId],urlFilter:'|https://www.google.com/search?',resourceTypes:['main_frame']
  },action:{type:'modifyHeaders',requestHeaders:[
    {header:'user-agent',operation:'set',value:'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1'},
    {header:'sec-ch-ua-mobile',operation:'set',value:'?1'}
  ]}}
  try {
    await chrome.declarativeNetRequest.updateSessionRules({removeRuleIds:[1],addRules:task.mobile?[rule]:[]})
    await chrome.tabs.update(tabId,{url:url.href})
    for (let i=0;i<24;i++) {
      await sleep(1000)
      const current = await chrome.tabs.get(tabId)
      if (current.status !== 'complete') continue
      // An inaccessible destination can be a consent or account redirect.
      if (!current.url || current.url.startsWith('https://www.google.com/sorry')) {
        challenge=true
        return {status:'verify'}
      }
      if (!sameSearch(current.url,url)) return {status:'error'}
      const [{result}] = await chrome.scripting.executeScript({target:{tabId},files:['read.js']})
      if (result === 'verify' || result === 'login') {
        challenge=true
        return {status:result}
      }
      if (result?.hits?.length && sameSearch(result.url,url)) {
        return {status:'ok',page:{hits:result.hits,next:result.next}}
      }
      if (i>=5) break
    }
    return {status:'error'}
  } finally {
    await chrome.declarativeNetRequest.updateSessionRules({removeRuleIds:[1]}).catch(()=>{})
    const current=await chrome.tabs.get(tabId).catch(()=>null)
    if (challenge && current) {
      await chrome.storage.session.set({challengeTab:tabId,expected:task.url})
    } else if (current && !current.active && sameSearch(current.url,url)) {
      await chrome.tabs.remove(tabId).catch(()=>{})
    }
  }
}

// Read the verified result once. Google may serve another challenge on a reload.
async function verifiedPage(tabId,expected) {
  const tab=await chrome.tabs.get(tabId).catch(()=>null)
  if (!tab?.url || !sameSearch(tab.url,expected)) return
  const [page]=await chrome.scripting.executeScript({target:{tabId},files:['read.js']}).catch(()=>[])
  const value=page?.result
  if (value?.hits?.length && sameSearch(value.url,expected)) return value
}
let checking=false
async function recover(id,expected) {
  if (checking || !expected || id==null) return false
  checking=true
  try {
    const page=await verifiedPage(id,new URL(expected))
    if (!page) return false
    // Retain the checkpoint until the native host actually requests the page.
    run('resume',{page,id})
    return true
  } finally {checking=false}
}
function run(action='tick',recovery) {
  if (running) {if (action!=='tick') queued=[action,recovery];return}
  running=true
  const port=chrome.runtime.connectNative(host)
  let finished=false
  function end() {
    if (finished) return
    finished=true
    running=false
    port.disconnect()
    if (queued) {const next=queued;queued=undefined;run(...next)}
  }
  port.onDisconnect.addListener(()=>{
    if (chrome.runtime.lastError || !finished) {
      badge('!')
      chrome.action.setTitle({title:'SerpVista · No se pudo conectar con la app. Pulsa para reintentar.'})
    }
    end()
  })
  port.onMessage.addListener(async task=>{
    if (task.type==='search') {
      await badge('…')
      const saved=recovery
      recovery=undefined
      const expected=new URL(task.url)
      const page=saved?.page || (saved?.tabId != null && !task.mobile
        ? await verifiedPage(saved.tabId,expected).catch(()=>null) : null)
      const result=page && sameSearch(page.url,expected)
        ? {status:'ok',page:{hits:page.hits,next:page.next}}
        : await scan(task).catch(()=>({status:'error'}))
      if (!finished) {
        port.postMessage({...result,url:task.url})
        if (saved?.page && sameSearch(saved.page.url,expected)) {
          const pending=await chrome.storage.session.get('challengeTab')
          if (pending.challengeTab===saved.id) await chrome.storage.session.remove(['challengeTab','expected'])
        }
      }
    } else if (task.type==='done') {
      end()
      await badge(task.blocked?'!':task.paused?'II':'')
      await chrome.action.setTitle({title:task.login?'SerpVista · Elegir cuenta de Google':task.blocked?'SerpVista · Verifica y pulsa para reintentar':'SerpVista · Conectado'})
      if (!task.blocked && !running) await chrome.storage.session.remove(['challengeTab','expected'])
      await chrome.storage.session.set({needsLogin:task.login})
      if (task.openLogin) await login()
    }
  })
  port.postMessage({action})
}
chrome.tabs.onUpdated.addListener(async(id,change,tab)=>{
  if (change.status!=='complete'||!tab.url?.startsWith('https://www.google.com/')) return
  const {loginTab,loginStarted,challengeTab,expected}=await chrome.storage.session.get(['loginTab','loginStarted','challengeTab','expected'])
  // The chooser may drop custom query parameters. Retry only from our own recent return tab.
  if (id===loginTab && Date.now()-loginStarted<900000 && new URL(tab.url).pathname==='/') {
    const slot=new URL(tab.url).searchParams.get('authuser')
    await chrome.storage.session.remove(['loginTab','loginStarted','accountSlot'])
    if (/^\d{1,3}$/.test(slot)) await chrome.storage.session.set({accountSlot:slot})
    run('signed-in')
  } else if (id===challengeTab && expected && sameSearch(tab.url,new URL(expected))) {
    for (let attempt=0;attempt<4;attempt++) {
      if (attempt) await sleep(600)
      if (await recover(id,expected)) break
    }
  }
})
// An auth redirect may replace the tab or finish while it is in the background.
chrome.tabs.onReplaced.addListener(async (added,removed)=>{
  const {challengeTab,expected}=await chrome.storage.session.get(['challengeTab','expected'])
  if (removed!==challengeTab || !expected) return
  await chrome.storage.session.set({challengeTab:added})
  await recover(added,expected)
})
chrome.tabs.onActivated.addListener(async ({tabId})=>{
  const {challengeTab,expected}=await chrome.storage.session.get(['challengeTab','expected'])
  if (tabId===challengeTab && !running) await recover(tabId,expected)
})
chrome.action.onClicked.addListener(async tab=>{
  if ((await chrome.storage.session.get('needsLogin')).needsLogin) await login()
  else run('resume',{tabId:tab?.id})
})
async function start(action) {
  await chrome.alarms.create('monitor',{periodInMinutes:0.5})
  run(action)
}
chrome.runtime.onInstalled.addListener(({reason})=>start(reason==='install'?'install':'tick'))
chrome.runtime.onStartup.addListener(()=>start('tick'))
chrome.alarms.onAlarm.addListener(async a=>{
  if (a.name!=='monitor' || running) return
  const {challengeTab,expected}=await chrome.storage.session.get(['challengeTab','expected'])
  if (!await recover(challengeTab,expected).catch(()=>false)) run()
})
