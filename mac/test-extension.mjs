// Exercise the service worker against a simulated Chrome API, without a profile or network.
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import vm from 'node:vm'
const event = () => ({addListener(fn){this.fn=fn}})
const messages=[], state={}, tabs=new Map(), rules=[]
const chrome={
  runtime:{onInstalled:event(),onStartup:event(),connectNative(){
    const port={onMessage:event(),onDisconnect:event(),disconnect(){},postMessage(msg){messages.push(msg)}}
    chrome.port=port
    return port
  }},
  tabs:{
    onUpdated:event(),onReplaced:event(),onActivated:event(),
    async create(params){const tab={...params,id:42,status:'complete'};tabs.set(42,tab);return tab},
    async update(id,params){Object.assign(tabs.get(id),params)},
    async get(id){return tabs.get(id)},
    async remove(id){tabs.delete(id)}
  },
  action:{onClicked:event(),async setBadgeText(){},async setTitle(){}},
  alarms:{onAlarm:event(),async create(){}},
  storage:{session:{async get(){return state},async set(data){Object.assign(state,data)},async remove(key){for(const k of [key].flat()) delete state[k]}}},
  declarativeNetRequest:{async updateSessionRules(rule){rules.push(rule)}},
  scripting:{async executeScript({target}){assert.equal(new URL(tabs.get(target.tabId).url).searchParams.get('authuser'),'1');return [{result:{hits:[{link:'https://example.org/',title:'Example'}],next:40,url:tabs.get(target.tabId).url}}]}}
}
const context=vm.createContext({chrome,URL,setTimeout:fn=>fn()})
vm.runInContext(readFileSync(new URL('../chrome/worker.js',import.meta.url),'utf8'),context)
await chrome.runtime.onInstalled.fn({reason:'install'})
assert.equal(messages.pop().action,'install')
await chrome.port.onMessage.fn({type:'done',blocked:true,login:true,openLogin:true})
const account=new URL(tabs.get(42).url)
assert.equal(account.pathname,'/AccountChooser')
assert.equal(account.host,'accounts.google.com')
const landing=account.searchParams.get('continue')
await chrome.tabs.onUpdated.fn(13,{status:'complete'},{url:landing})
assert.equal(messages.length,0)
await chrome.tabs.onUpdated.fn(42,{status:'complete'},{url:'https://www.google.com/?pli=1&authuser=1'})
assert.equal(messages.pop().action,'signed-in')
assert.equal(state.accountSlot,'1')
assert.equal(state.loginTab,undefined)
const url='https://www.google.com/search?q=paper&start=30&hl=en&gl=ca'
await chrome.port.onMessage.fn({type:'search',url,mobile:true})
assert.equal(messages.pop().page.next,40)
assert.equal(rules[0].addRules[0].condition.tabIds[0],42)
assert.equal(rules.at(-1).removeRuleIds[0],1)
assert.equal(tabs.size,0)
assert.equal(vm.runInContext('sameSearch("https://www.google.com/search?q=paper&start=40",new URL("https://www.google.com/search?q=paper&start=30"))',context),false)
console.log('Extension OK: account chooser, scoped resume, mobile rule cleanup and page validation')
await chrome.port.onMessage.fn({type:'done',paused:true,blocked:true})
const expected=new URL(url)
expected.searchParams.set('authuser','1')
state.challengeTab=42
state.expected=url
tabs.set(42,{url:expected.href})
await chrome.tabs.onUpdated.fn(42,{status:'complete'},{url:expected.href.replace('start=30','start=40')})
assert.equal(messages.length,0)
await chrome.tabs.onUpdated.fn(42,{status:'complete'},{url:expected.href})
assert.equal(messages.pop().action,'resume')
assert.equal(state.challengeTab,42)
console.log('Challenge tab resumes only at the expected offset')
await chrome.port.onMessage.fn({type:'search',url,mobile:false})
assert.equal(messages.pop().page.next,40)
assert.equal(state.challengeTab,undefined)
assert.equal(tabs.get(42).url,expected.href)
assert.equal(rules.length,2)
await chrome.port.onMessage.fn({type:'done',paused:true,blocked:true})
state.challengeTab=42
state.expected=url
await chrome.alarms.onAlarm.fn({name:'monitor'})
assert.equal(messages.pop().action,'resume')
await chrome.port.onMessage.fn({type:'search',url,mobile:false})
assert.equal(messages.pop().page.next,40)
assert.equal(rules.length,2)
await chrome.port.onMessage.fn({type:'done',paused:true,blocked:true})
await chrome.action.onClicked.fn({id:42})
assert.equal(messages.pop().action,'resume')
await chrome.port.onMessage.fn({type:'search',url,mobile:false})
assert.equal(messages.pop().page.next,40)
assert.equal(rules.length,2)
console.log('Verified page reused without navigation after update, alarm or explicit click')

await chrome.port.onMessage.fn({type:'done',paused:true,blocked:true})
state.challengeTab=41
state.expected=url
await chrome.tabs.onActivated.fn({tabId:42})
assert.equal(messages.length,0)
await chrome.tabs.onReplaced.fn(42,41)
assert.equal(messages.pop().action,'resume')
assert.equal(state.challengeTab,42)
await chrome.port.onMessage.fn({type:'search',url,mobile:false})
assert.equal(messages.pop().page.next,40)
assert.equal(state.challengeTab,undefined)
console.log('Tab replacement keeps the verified checkpoint until the native request')
