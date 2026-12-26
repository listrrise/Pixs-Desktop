// Only the user-selected chat is eligible for reconnection. No audio or messages in storage.
const api=globalThis.browser||globalThis.chrome;
const action=api.action||api.browserAction;
let current=null,serial=Promise.resolve(),backoff=0;
function badge(text){action.setBadgeText({text});}
function route(url){
  try{
    const u=new URL(url);
    if(u.origin!=="https://chatgpt.com")return null;
    return /^\/(?:g\/[^/]+\/)?c\/[a-zA-Z0-9_-]+\/?$/.test(u.pathname) ? u.pathname : null;
  }catch{return null;}
}
function send(tab,msg){return api.tabs.sendMessage(tab,msg);}
function close(s=current){
  if(!s||current!==s)return;
  current=null;
  try{s.port.disconnect();}catch{}
  send(s.id,{op:"disconnect"}).catch(()=>{});
  badge("");
}
function enqueue(work){
  serial=serial.then(work).catch(()=>{close();badge("!");});
  return serial;
}
async function link(id,path){
  if(current)return;
  const tab=await api.tabs.get(id);
  if(tab.incognito||!tab.url||new URL(tab.url).origin!=="https://chatgpt.com"||
     new URL(tab.url).pathname!==path)return;
  const ready=await send(id,{op:"available",path});
  if(!ready?.ok)return;
  const port=api.runtime.connectNative("org.pixs.voice");
  const s={id,path,port,online:false};
  current=s;badge("…");
  port.onDisconnect.addListener(()=>{
    void api.runtime.lastError;
    if(current===s){close(s);backoff=Date.now()+3500;badge("…");}
  });
  const fail=(msg,why)=>{if(current===s)port.postMessage({op:"error",id:msg.id,message:why});};
  port.onMessage.addListener(msg=>{
    if(current!==s)return;
    if(msg.op==="connected"){
      send(id,{op:"connect",path:s.path}).then(reply=>{
        if(current!==s)return;
        if(!reply?.ok){close(s);return;}
        s.online=true;badge("ON");
      }).catch(()=>close(s));
    }else if(msg.op==="error"&&!msg.id){badge("!");}
    else if(msg.op==="ask"){
      if(!s.online){fail(msg,"Вкладка подключается");return;}
      send(id,{...msg,path:s.path}).then(reply=>{
        if(!reply?.ok)fail(msg,reply?.message||"Вкладка не приняла запрос");
      }).catch(()=>fail(msg,"Вкладка закрыта. Проверь черновик."));
    }
  });
}
action.onClicked.addListener(tab=>enqueue(async()=>{
  if(tab.incognito||!tab.url||new URL(tab.url).origin!=="https://chatgpt.com"){badge("!");return;}
  const path=new URL(tab.url).pathname;
  const saved=(await api.storage.local.get("chat")).chat;
  if((current?.id===tab.id&&current.path===path)||(!current&&saved===path)){
    await api.storage.local.remove("chat");close();badge("");return;
  }
  close();
  await api.storage.local.remove("chat");
  if(route(tab.url))await api.storage.local.set({chat:path});
  else if(path!=="/"){badge("!");return;}
  backoff=0;
  await link(tab.id,path);
}));
api.runtime.onMessage.addListener((msg,sender)=>{
  const id=sender.tab?.id;
  if(id==null||sender.tab.incognito||sender.frameId!==0)return;
  if(msg.op==="presence"){
    void enqueue(async()=>{
      if(current||Date.now()<backoff)return;
      const path=route(sender.url);
      if(path&&path===msg.path&&(await api.storage.local.get("chat")).chat===path)await link(id,path);
    });
    return;
  }
  const s=current;
  if(!s||s.id!==id)return;
  if(msg.op==="moved"){
    void enqueue(async()=>{
      if(current!==s)return;
      const t=await api.tabs.get(id);
      if(s.path==="/"&&msg.submitted&&route(t.url)===msg.path){
        s.path=msg.path;await api.storage.local.set({chat:s.path});
      }else if(s.path!==msg.path)close(s);
    });
  }else if(["sent","reply","finished","error","fallback"].includes(msg.op)){
    try{s.port.postMessage(msg);}catch{close(s);}
  }
});
api.tabs.onRemoved.addListener(id=>{if(id===current?.id)close();});
api.tabs.onUpdated.addListener((id,change)=>{
  if(id!==current?.id)return;
  if(change.status==="loading"||(change.url&&new URL(change.url).origin!=="https://chatgpt.com"))close();
  else if(change.url&&current.path!=="/"&&new URL(change.url).pathname!==current.path)close();
});
