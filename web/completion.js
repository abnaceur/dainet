((root) => {
  "use strict";
  const SEGMENT_TOKENS=32;
  const MAX_RESPONSE_TOKENS=128;
  const CONTINUE_PROMPT="Continue exactly where the previous response stopped. Do not repeat earlier text. Finish the answer as soon as it is complete.";
  function plan(total) {
    if(!Number.isInteger(total) || total<1 || total>MAX_RESPONSE_TOKENS)throw new RangeError("invalid response token limit");
    const result=[];
    for(let remaining=total;remaining>0;remaining-=SEGMENT_TOKENS)result.push(Math.min(SEGMENT_TOKENS,remaining));
    return result;
  }
  function messages(prompt, prior="") {
    if(!prior)return [{role:"user",content:prompt}];
    return [{role:"user",content:prompt},{role:"assistant",content:prior},{role:"user",content:CONTINUE_PROMPT}];
  }
  const api=Object.freeze({SEGMENT_TOKENS,MAX_RESPONSE_TOKENS,plan,messages});
  if(typeof module==="object"&&module.exports)module.exports=api;
  else Object.defineProperty(root,"DAInetCompletion",{value:api,writable:false,configurable:false});
})(globalThis);
