/* Visible ChatGPT composer only. Never read authentication or call private APIs. */
const api=globalThis.browser||globalThis.chrome;
let connected=false,busy=false,generation=0;
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const output=(id,op,extra={})=>api.runtime.sendMessage({id,op,...extra}).catch(()=>{});
function notice(text){
  let el=document.getElementById("pixs-voice-status");
  if(!el){el=document.createElement("div");el.id="pixs-voice-status";Object.assign(el.style,{position:"fixed",right:"18px",bottom:"92px",zIndex:"2147483647",background:"#24202c",color:"#fff",border:"1px solid #786395",borderRadius:"12px",padding:"10px 14px",font:"13px sans-serif",boxShadow:"0 2px 12px #0005",pointerEvents:"none"});document.body.appendChild(el);}
  el.textContent=text;
}
const visible=e=>!!e&&e.getClientRects().length>0;
const messages=role=>Array.from(document.querySelectorAll('[data-message-author-role="'+role+'"]'));
const textOf=e=>(e?.innerText||"").trim();
const normalized=s=>s.replace(/\s+/g," ").trim();
const composer=()=>document.querySelector("#prompt-textarea");
const sendButton=()=>document.querySelector('button[data-testid="send-button"],button#composer-submit-button[aria-label="Send prompt"],button#composer-submit-button[aria-label="Отправить запрос"],button[aria-label="Send message"],button[aria-label="Отправить сообщение"]');
const generating=()=>!!document.querySelector('button[data-testid="stop-button"],button[aria-label="Stop generating"],button[aria-label="Остановить генерацию"]');
function speak(text,valid){
  return new Promise(resolve=>{
    if(!("speechSynthesis" in window)){resolve(false);return;}
    const voice=speechSynthesis.getVoices().find(v=>v.localService&&v.lang.toLowerCase().startsWith("ru"));
    if(!voice||!valid()){resolve(false);return;}
    const utterance=new SpeechSynthesisUtterance(text.slice(0,2400));utterance.voice=voice;utterance.lang=voice.lang;
    const timeout=setTimeout(()=>{speechSynthesis.cancel();resolve(false);},100000);
    utterance.onend=()=>{clearTimeout(timeout);resolve(true);};
    utterance.onerror=()=>{clearTimeout(timeout);resolve(false);};
    speechSynthesis.speak(utterance);
  });
}
async function ask(msg){
  if(!connected||busy)return;
  busy=true;const gen=generation,valid=()=>connected&&gen===generation;
  const fail=message=>{output(msg.id,"error",{message});notice(message);};
  try{
    if(typeof msg.text!=="string"||!msg.text.trim()||msg.text.length>600)throw Error("Некорректная фраза");
    const box=composer();
    if(!visible(box)||generating())throw Error("Открой обычный чат ChatGPT");
    if(textOf(box)||box.value?.trim())throw Error("Поле ввода занято. Пикс не заменит черновик.");
    const users=messages("user").length,assistants=messages("assistant").length;
    const question=msg.text.trim();
    const before=location.pathname;
    box.focus();
    if(box instanceof HTMLTextAreaElement){
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,"value").set.call(box,question);
      box.dispatchEvent(new Event("input",{bubbles:true}));
    }else if(!document.execCommand("insertText",false,question))throw Error("Не удалось вставить фразу");
    let current,button;
    for(let i=0;i<30&&valid();i++){
      await sleep(100);current=composer();button=sendButton();
      if(visible(button)&&!button.disabled&&normalized(textOf(current)||current?.value||"")===normalized(question))break;
    }
    if(!valid()||location.pathname!==before||normalized(textOf(current)||current?.value||"")!==normalized(question)||!visible(button)||button.disabled||generating())throw Error("Запрос не отправлен; проверь поле ввода");
    button.click(); // exactly once; never retry on failure
    let user=null;
    for(let i=0;i<60&&valid();i++){
      const currentUsers=messages("user");
      user=currentUsers.length===users+1&&normalized(textOf(currentUsers.at(-1)))===normalized(question)?currentUsers.at(-1):null;
      if(user)break;await sleep(250);
    }
    if(!valid())return;
    if(!user)throw Error("Отправка не подтверждена; повторно не отправляю");
    output(msg.id,"sent");notice("Пикс · ChatGPT отвечает…");
    // Match only the new assistant message after the exact submitted user turn.
    let last="",stable=0,chatPath=location.pathname;
    for(let i=0;i<600&&valid();i++){
      if(chatPath==="/"&&location.pathname.startsWith("/c/"))chatPath=location.pathname;
      if(location.pathname!==chatPath)throw Error("Вкладка переключилась на другой чат");
      const currentUsers=messages("user"),currentAssistants=messages("assistant");
      if(currentUsers.length!==users+1||normalized(textOf(currentUsers.at(-1)))!==normalized(question))throw Error("Появилось другое сообщение; озвучивание отменено");
      user=currentUsers.at(-1);
      const candidate=currentAssistants.length===assistants+1&&user.compareDocumentPosition(currentAssistants.at(-1))&Node.DOCUMENT_POSITION_FOLLOWING?currentAssistants.at(-1):null;
      const value=textOf(candidate);
      if(value&&value===last&&!generating())stable++;else stable=0;
      last=value;
      if(stable>=6){
        output(msg.id,"reply",{text:value.slice(0,6000)});
        notice("Пикс · ответ получен");
        const spoken=await speak(value,valid);
        if(valid()){
          if(spoken)output(msg.id,"finished",{message:"Слушаю…"});
          else output(msg.id,"fallback",{text:value.slice(0,2400)});
          notice(spoken?"Пикс · слушаю":"Пикс · ответ в чате (нет локального голоса)");
        }
        return;
      }
      await sleep(250);
    }
    if(valid())throw Error("Ответ ChatGPT не дождался завершения");
  }catch(e){if(valid())fail(e.message||"Не удалось отправить фразу");}
  finally{busy=false;}
}
api.runtime.onMessage.addListener((msg,sender,sendResponse)=>{
  if(msg.op==="connect"){connected=true;generation++;notice("Пикс подключён · скажи «Пикс, …»");sendResponse({ok:true});return false;}
  if(msg.op==="disconnect"){connected=false;generation++;if("speechSynthesis" in window)speechSynthesis.cancel();document.getElementById("pixs-voice-status")?.remove();return;}
  if(msg.op==="notice"){notice(msg.text);return;}
  if(msg.op==="ask"){if(!connected||busy){sendResponse({ok:false,message:"Вкладка не подключена или занята"});return false;}sendResponse({ok:true});void ask(msg);return false;}
});
