#!/usr/bin/env node
"use strict";
const assert=require("node:assert/strict");
const {segments}=require("../web/response.js");

assert.deepEqual(segments("ordinary response"),[{kind:"text",text:"ordinary response"}]);
assert.deepEqual(segments("Here:\n```python\nprint('<safe>')\n```\nDone."),[
  {kind:"text",text:"Here:"},
  {kind:"code",language:"python",text:"print('<safe>')"},
  {kind:"text",text:"Done."},
]);
assert.deepEqual(segments("```rust\nfn main() {"),[
  {kind:"code",language:"rust",text:"fn main() {"},
]);
assert.deepEqual(segments("```\n<script>alert(1)</script>"),[
  {kind:"code",language:"",text:"<script>alert(1)</script>"},
]);
console.log("WEB_RESPONSE_FENCED_AND_TRUNCATED_CODE_GATE_PASS");
