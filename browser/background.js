/* Explicitly link one ChatGPT tab, via browser-native messaging. */
const api=globalThis.browser||globalThis.chrome;
const action=api.action||api.browserAction;
let linked=null,port=null;
function badge(text){action.setBadgeText({text});}
function disconnect(){
  const old=port,tab=linked;port=null;linked=null;badge("");
  if(tab!==null)api.tabs.sendMessage(tab,{op:"disconnect"}).catch(()=>{});
  if(old)try{old.disconnect();}catch{}
}
action.onClicked.addListener(async tab=>{
  if(linked===tab.id){disconnect();return;}
  disconnect();
  if(!tab.url||new URL(tab.url).origin!=="https://chatgpt.com"){badge("!");return;}
  try{
    await api.tabs.sendMessage(tab.id,{op:"connect"});
    linked=tab.id;const p=api.runtime.connectNative("org.pixs.voice");port=p;badge("…");
    p.onMessage.addListener(msg=>{
      if(p!==port)return;
      if(msg.op==="connected"){badge("ON");return;}
      if(msg.op==="error"&&!msg.id){badge("!");api.tabs.sendMessage(linked,{op:"notice",text:msg.message}).catch(()=>{});return;}
      if(msg.op==="ask")api.tabs.sendMessage(linked,msg).then(reply=>{
        if(!reply?.ok&&p===port)p.postMessage({op:"error",id:msg.id,message:reply?.message||"Вкладка не приняла запрос"});
      }).catch(()=>{if(p===port)p.postMessage({op:"error",id:msg.id,message:"Обнови вкладку и подключи Pixs снова"});});
    });
    p.onDisconnect.addListener(()=>{if(p===port)disconnect();});
  }catch{disconnect();badge("!");}
});
api.runtime.onMessage.addListener((msg,sender)=>{
  if(port&&sender.tab?.id===linked&&["sent","reply","finished","error","fallback"].includes(msg.op)){
    try{port.postMessage(msg);}catch{disconnect();}
  }
});
api.tabs.onRemoved.addListener(id=>{if(id===linked)disconnect();});
api.tabs.onUpdated.addListener((id,change)=>{if(id===linked&&(change.status==="loading"||change.url&&new URL(change.url).origin!=="https://chatgpt.com"))disconnect();});
