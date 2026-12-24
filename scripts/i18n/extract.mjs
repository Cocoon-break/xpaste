import ts from 'typescript';
import fs from 'node:fs';
import {pathToFileURL} from 'node:url';

export const han = /\p{Script=Han}/u;
export function literals(code,file,visit) {
  const source = ts.createSourceFile(file,code,ts.ScriptTarget.Latest,true);
  function walk(n){
    if (ts.isStringLiteralLike(n) && !ts.isLiteralTypeNode(n.parent) && n.parent.name !== n && han.test(n.text)) {
      visit(n,n.text,[]);
    } else if (ts.isTemplateExpression(n)) {
      const text=n.head.text+n.templateSpans.map((s,i)=>'$'+'{'+i+'}'+s.literal.text).join('');
      if(han.test(text)) visit(n,text,n.templateSpans);
    }
    ts.forEachChild(n,walk);
  }
  walk(source);
}
export function htmlKeys(text) {
  const parts=text.replace(/<!--[\s\S]*?-->/g,'').replace(/<(?:script|style)\b[^>]*>[\s\S]*?<\/(?:script|style)>/g,'');
  const keys=[...parts.matchAll(/(?:^|>)([^<>]+)(?=<|$)|(?:title|placeholder|aria-label|alt|data-tip|data-title|data-verb)="([^"]+)"/g)].map(m=>(m[1]??m[2]).trim()).filter(t=>han.test(t));
  return keys;
}
export function collect(files){
  const keys=new Set();
  for(const f of files){
    const text=fs.readFileSync(f,'utf8');
    if(f.endsWith('.html')) htmlKeys(text).forEach(k=>keys.add(k));
    else literals(text,f,(_,s)=>{
      if(/<\/?[a-z][\w-]*[ >]/i.test(s)) htmlKeys(s).forEach(k=>keys.add(k));
      else keys.add(s);
    });
  }
  return [...keys];
}
if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) {
  const files=process.argv.slice(2).filter(f=>!/(\.test|\/en)\.ts$/.test(f));
  console.log(JSON.stringify(collect(files),null,2));
}
