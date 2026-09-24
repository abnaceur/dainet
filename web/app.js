(() => {
  "use strict";
  const $ = (id) => document.getElementById(id);
  const els = {model:$("model"),mode:$("mode"),tokens:$("tokens"),budget:$("budget"),prompt:$("prompt"),send:$("send"),cancel:$("cancel"),status:$("run-status"),conversation:$("conversation"),empty:$("empty-state"),settings:$("settings"),summary:$("execution-summary"),detail:$("model-detail")};
  const fragment = new URLSearchParams(location.hash.slice(1));
  const token = fragment.get("token") || "";
  history.replaceState(null, "", location.pathname);
  let controller = null;
  let startedAt = 0;
  let ticker = null;
  let models = [];

  function auth() { return {"Authorization": `Bearer ${token}`, "Content-Type": "application/json"}; }
  function setStatus(text, error=false) { els.status.textContent=text; els.status.classList.toggle("error",error); }
  function resizePrompt() { els.prompt.style.height="auto"; els.prompt.style.height=Math.min(180,els.prompt.scrollHeight)+"px"; }
  function updateSummary() {
    const label=els.mode.options[els.mode.selectedIndex]?.text || "Automatic";
    els.summary.textContent=`${label} · ${els.tokens.value} tokens · ${els.budget.value} max credits`;
    const selected=models.find((model)=>model.id===els.model.value);
    els.detail.textContent=selected ? `${selected.name || "Stored model"} · ${selected.architecture || "unknown architecture"} · ${(selected.strategies || []).join(" + ") || "execution policy unavailable"}${selected.test_fixture ? " · protocol test fixture" : ""}` : "";
  }
  function renderAssistant(bubble, text) {
    bubble.replaceChildren();
    for(const segment of globalThis.DAInetResponse.segments(text)){
      if(segment.kind==="text"){const prose=document.createElement("div");prose.className="response-text";prose.textContent=segment.text;bubble.append(prose);continue;}
      const block=document.createElement("section");block.className="code-block";
      const header=document.createElement("div");header.className="code-header";
      const label=document.createElement("span");label.textContent=segment.language || "code";
      const copy=document.createElement("button");copy.type="button";copy.className="copy-code";copy.textContent="Copy";copy.setAttribute("aria-label",`Copy ${segment.language || "code"} snippet`);
      copy.addEventListener("click",async()=>{try{await navigator.clipboard.writeText(segment.text);copy.textContent="Copied";setTimeout(()=>{copy.textContent="Copy";},1500);}catch(_){setStatus("Browser denied clipboard access. Select the code to copy it.",true);}});
      const pre=document.createElement("pre"),content=document.createElement("code");content.textContent=segment.text;pre.append(content);header.append(label,copy);block.append(header,pre);bubble.append(block);
    }
  }
  function addMessage(role, text="") {
    els.empty.hidden=true;
    const item=document.createElement("article"); item.className=`message ${role}`;
    const avatar=document.createElement("div"); avatar.className="avatar"; avatar.textContent=role==="user"?"YOU":"AI";
    const content=document.createElement("div");
    const meta=document.createElement("div"); meta.className="message-meta"; meta.textContent=role==="user"?"You":"DAInet model";
    const bubble=document.createElement("div"); bubble.className="bubble";bubble.responseText=text;
    if(role==="assistant")renderAssistant(bubble,text);else bubble.textContent=text;
    content.append(meta,bubble); item.append(avatar,content); els.conversation.append(item); item.scrollIntoView({behavior:"smooth",block:"end"});
    return bubble;
  }
  function setRunning(running) {
    els.send.disabled=running || !models.length; els.cancel.hidden=!running; els.prompt.disabled=running; els.model.disabled=running; els.mode.disabled=running; els.tokens.disabled=running; els.budget.disabled=running;
  }
  function stopTicker() { if(ticker){clearInterval(ticker);ticker=null;} }
  function startTicker() {
    startedAt=Date.now(); stopTicker(); ticker=setInterval(()=>setStatus(`Model is working · ${Math.floor((Date.now()-startedAt)/1000)} seconds elapsed`),1000);
  }
  function reviewCommunity(mode, budget, tokens) {
    if(mode==="local")return Promise.resolve(true);
    const dialog=$("spend-review"),detail=$("review-detail");
    detail.textContent=`Execution: ${mode === "auto" ? "Automatic (may select a peer)" : "Community peer"} · Output limit: ${tokens} tokens · Maximum charge: ${budget} provisional credits.`;
    return new Promise((resolve)=>{
      const finish=(accepted)=>{dialog.close();resolve(accepted);};
      $("review-confirm").onclick=()=>finish(true);$("review-cancel").onclick=()=>finish(false);
      dialog.oncancel=(event)=>{event.preventDefault();finish(false);};
      dialog.showModal();
    });
  }
  async function load() {
    if(!token){setStatus("Open this page from the DAInet desktop app to authorize a local session.",true);return;}
    try {
      const [modelResponse,statusResponse]=await Promise.all([fetch("/v1/models",{headers:auth()}),fetch("/v1/status",{headers:auth()})]);
      if(!modelResponse.ok || !statusResponse.ok)throw new Error("The local session was not authorized.");
      const modelBody=await modelResponse.json(); const node=await statusResponse.json();
      models=(modelBody.data || []).sort((a,b)=>(a.test_fixture===b.test_fixture?String(a.name).localeCompare(String(b.name)):a.test_fixture?1:-1));
      els.model.replaceChildren();
      for(const model of models){const option=document.createElement("option");option.value=model.id;option.textContent=`${model.name || model.id.slice(0,18)}${model.test_fixture?" · test fixture":""}`;els.model.append(option);}
      $("peer-count").textContent=node.connected_peers;$("compute-count").textContent=node.compute_peers;$("credit-count").textContent=node.available_credits ?? "—";$("network-state").textContent=node.paused?"Paused":node.connected_peers?"Peer network online":"Node online";
      setStatus(models.length?"Ready. Your session stays on this machine.":"No admitted model is available on this node.",!models.length);setRunning(false);updateSummary();
    } catch(error){setStatus(error.message || "Could not connect to the local DAInet node.",true);}
  }
  function parseEvent(block, bubble) {
    for(const line of block.split("\n")){
      if(!line.startsWith("data:"))continue;
      const raw=line.slice(5).trim(); if(!raw || raw==="[DONE]")continue;
      const data=JSON.parse(raw); if(data.error)throw new Error(data.error.message || data.error.code || "Inference failed");
      const text=data.choices?.[0]?.delta?.content || ""; if(text){bubble.classList.remove("typing");bubble.responseText+=text;renderAssistant(bubble,bubble.responseText);bubble.parentElement.parentElement.scrollIntoView({behavior:"smooth",block:"end"});}
    }
  }
  async function run(event) {
    event.preventDefault(); const prompt=els.prompt.value.trim(); if(!prompt || controller)return;
    const tokens=Number(els.tokens.value),budget=Number(els.budget.value),mode=els.mode.value;
    if(mode==="community" && budget<tokens){setStatus(`Maximum credits must be at least ${tokens} for this community request.`,true);els.budget.focus();return;}
    if(!await reviewCommunity(mode,budget,tokens)){setStatus("Request cancelled before submission. No credits were reserved.");return;}
    addMessage("user",prompt); const bubble=addMessage("assistant");bubble.classList.add("typing");els.prompt.value="";resizePrompt();controller=new AbortController();setRunning(true);startTicker();
    try{
      const response=await fetch("/v1/chat/completions",{method:"POST",headers:auth(),signal:controller.signal,body:JSON.stringify({model:els.model.value,messages:[{role:"user",content:prompt}],stream:true,max_tokens:tokens,temperature:0,top_p:1,mode,max_budget:budget})});
      if(!response.ok){const body=await response.json().catch(()=>({}));throw new Error(body.error?.message || `Request failed (${response.status})`);}
      const reader=response.body.getReader(),decoder=new TextDecoder();let pending="";
      while(true){const {done,value}=await reader.read();pending+=decoder.decode(value || new Uint8Array(),{stream:!done});let boundary;while((boundary=pending.indexOf("\n\n"))>=0){const block=pending.slice(0,boundary);pending=pending.slice(boundary+2);parseEvent(block,bubble);}if(done)break;}
      bubble.classList.remove("typing");setStatus(`Completed in ${Math.max(1,Math.round((Date.now()-startedAt)/1000))} seconds.`);
    }catch(error){bubble.classList.remove("typing");if(!bubble.responseText){bubble.responseText=error.name==="AbortError"?"Request cancelled.":"No response was produced.";renderAssistant(bubble,bubble.responseText);}setStatus(error.name==="AbortError"?"Request cancelled.":(error.message || "Inference failed."),error.name!=="AbortError");}
    finally{stopTicker();controller=null;setRunning(false);els.prompt.focus();}
  }

  $("settings-toggle").addEventListener("click",()=>{els.settings.hidden=!els.settings.hidden;$("settings-toggle").setAttribute("aria-expanded",String(!els.settings.hidden));});
  $("new-chat").addEventListener("click",()=>{els.conversation.replaceChildren();els.empty.hidden=false;setStatus("Ready. Conversation cleared from this browser view.");els.prompt.focus();});
  document.querySelectorAll("[data-prompt]").forEach((button)=>button.addEventListener("click",()=>{els.prompt.value=button.dataset.prompt;resizePrompt();els.prompt.focus();}));
  [els.model,els.mode,els.tokens,els.budget].forEach((input)=>input.addEventListener("change",updateSummary));
  els.tokens.addEventListener("change",()=>{if(Number(els.budget.value)<Number(els.tokens.value))els.budget.value=els.tokens.value;updateSummary();});
  els.prompt.addEventListener("input",resizePrompt);els.prompt.addEventListener("keydown",(event)=>{if(event.key==="Enter"&&event.ctrlKey){event.preventDefault();$("composer").requestSubmit();}});
  els.cancel.addEventListener("click",()=>controller?.abort());$("composer").addEventListener("submit",run);load();
})();
