((root) => {
  "use strict";
  function segments(value) {
    const result=[];let kind="text",language="",lines=[];
    const flush=(force=false)=>{const text=lines.join("\n");if(text || force)result.push(kind==="code"?{kind,text,language}:{kind,text});lines=[];};
    for(const line of String(value).split("\n")){
      const fence=line.match(/^\s*```([A-Za-z0-9_+.#-]{0,32})\s*$/);
      if(!fence){lines.push(line);continue;}
      if(kind==="code"){flush(true);kind="text";language="";}
      else{flush();kind="code";language=fence[1].toLowerCase();}
    }
    flush(kind==="code");
    return result;
  }
  const api=Object.freeze({segments});
  if(typeof module==="object"&&module.exports)module.exports=api;
  else Object.defineProperty(root,"DAInetResponse",{value:api,writable:false,configurable:false});
})(globalThis);
