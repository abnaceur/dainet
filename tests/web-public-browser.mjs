// Actual disposable Chrome session against the real daemon created by
// management-smoke.py --browser. No synthetic quotes, payments or models.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {mkdtemp,readFile,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
const pause=(ms)=>new Promise((resolve)=>setTimeout(resolve,ms));
const directory=await mkdtemp(join(tmpdir(),"dainet-browser-"));
const browser=spawn("google-chrome",["--headless=new","--disable-gpu","--no-first-run","--disable-extensions","--remote-debugging-port=0","--remote-debugging-address=127.0.0.1",`--user-data-dir=${directory}`,"about:blank"],{stdio:"ignore"});
let socket;
try{
  let port;
  for(let n=0;n<100;n++){
    try{port=Number((await readFile(join(directory,"DevToolsActivePort"),"utf8")).split("\n")[0]);break;}catch(_){await pause(100);}
  }
  assert(port,"Chrome debugging endpoint did not start");
  const pages=await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  socket=new WebSocket(pages.find((page)=>page.type==="page").webSocketDebuggerUrl);
  await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject;});
  let sequence=0;const pending=new Map();const exceptions=[];
  socket.onmessage=({data})=>{const message=JSON.parse(data);if(message.method==="Runtime.exceptionThrown")exceptions.push(message.params.exceptionDetails.text);if(message.id){const handler=pending.get(message.id);pending.delete(message.id);message.error?handler.reject(new Error(message.error.message)):handler.resolve(message.result);}};
  const command=(method,params={})=>new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});socket.send(JSON.stringify({id,method,params}));});
  const evaluate=async(expression)=>(await command("Runtime.evaluate",{expression,returnByValue:true,awaitPromise:true})).result.value;
  await command("Runtime.enable");await command("Page.enable");
  await command("Page.navigate",{url:process.argv[2]});
  let state;
  for(let n=0;n<100;n++){
    state=await evaluate(`(()=>{const status=document.getElementById('run-status');return status?{status:status.textContent,history:document.getElementById('public-history').hidden,tokens:document.getElementById('tokens').max,credits:document.getElementById('credit-count').textContent,fragment:location.hash}:null})()`);
    if(state?.status.startsWith("No admitted model"))break;
    await pause(100);
  }
  assert.equal(state?.history,false);assert.equal(state?.tokens,"32");assert.equal(state?.credits,"—");assert.equal(state?.fragment,"");assert.match(state?.status || "",/^No admitted model/);
  await evaluate("document.getElementById('refresh-public').click()");await pause(200);
  assert.equal(await evaluate("document.getElementById('public-requests').options.length"),0);
  const denied=await evaluate("fetch('/v1/public/requests',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({accept:true})}).then(r=>r.status)");
  assert.equal(denied,401);assert.deepEqual(exceptions,[]);
  console.log("REAL_BROWSER_PUBLIC_HISTORY_NO_BALANCE_NO_UNAPPROVED_SPEND_PASS");
}finally{
  socket?.close();browser.kill("SIGTERM");
  await new Promise((resolve)=>{if(browser.exitCode!==null)resolve();else browser.once("exit",resolve);});
  await rm(directory,{recursive:true,force:true});
}
