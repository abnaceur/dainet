#!/usr/bin/env node
"use strict";
const assert=require("node:assert/strict");
const completion=require("../web/completion.js");

assert.deepEqual(completion.plan(1),[1]);
assert.deepEqual(completion.plan(32),[32]);
assert.deepEqual(completion.plan(33),[32,1]);
assert.deepEqual(completion.plan(128),[32,32,32,32]);
assert.throws(()=>completion.plan(129),RangeError);
assert.deepEqual(completion.messages("question"),[{role:"user",content:"question"}]);
const continued=completion.messages("question","partial answer");
assert.deepEqual(continued.slice(0,2),[{role:"user",content:"question"},{role:"assistant",content:"partial answer"}]);
assert.match(continued[2].content,/Do not repeat/);
console.log("WEB_COMPLETION_BOUNDED_CONTINUATION_GATE_PASS");
