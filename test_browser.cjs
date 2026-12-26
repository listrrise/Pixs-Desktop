const vm=require('node:vm'),assert=require('node:assert/strict'),fs=require('node:fs');
const event=()=>({addListener(fn){this.fire=fn;}});
const tab={id:1,url:"https://chatgpt.com/c/abc"};
const storage={},ports=[];
let badge="";
const browser={
 action:{onClicked:event(),setBadgeText({text}){badge=text;}},
 tabs:{onRemoved:event(),onUpdated:event(),async get(){return tab;},async sendMessage(){return {ok:true};}},
 storage:{local:{async set(x){Object.assign(storage,x);},async get(){return {...storage};},async remove(key){delete storage[key];}}},
 runtime:{onMessage:event(),connectNative(){
    const port={onMessage:event(),onDisconnect:event(),disconnect(){this.closed=true;}};
    ports.push(port);return port;
 }}
};
const ctx=vm.createContext({browser,URL});
vm.runInContext(fs.readFileSync(__dirname+'/browser/background.js','utf8'),ctx);
const flush=()=>new Promise(resolve=>setImmediate(resolve));
async function presence(){
 const url=new URL(tab.url);
 browser.runtime.onMessage.fire({op:"presence",path:url.pathname},{tab,frameId:0,url:tab.url});
 await flush();
}
(async()=>{
 await presence();assert.equal(ports.length,0);
 await browser.action.onClicked.fire(tab);
 assert.equal(storage.chat,"/c/abc");
 ports[0].onMessage.fire({op:"connected"});await flush();assert.equal(badge,"ON");
 browser.tabs.onUpdated.fire(1,{status:"loading"});assert.ok(ports[0].closed);
 tab.url="https://chatgpt.com/c/xyz";await presence();assert.equal(ports.length,1);
 tab.url="https://example.com/c/abc";await presence();assert.equal(ports.length,1);
 tab.url="https://chatgpt.com/c/abc";tab.incognito=true;await presence();assert.equal(ports.length,1);
 tab.incognito=false;await presence();assert.equal(ports.length,2);
 await presence();assert.equal(ports.length,2);
 await browser.action.onClicked.fire(tab);assert.ok(ports[1].closed);assert.equal(storage.chat,undefined);
 await presence();assert.equal(ports.length,2);
 console.log('Pixs Voice selection, reconnect, isolation and unlink passed.');
})().catch(err=>{console.error(err);process.exitCode=1;});
