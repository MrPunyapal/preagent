'use strict';
const fs=require('node:fs'),path=require('node:path'),os=require('node:os'),assert=require('node:assert/strict'),{test,before,after}=require('node:test'),{spawnSync}=require('node:child_process');
const original=path.resolve(__dirname,'..');
let artifacts;
const catalog=require(path.join(original,'locks/catalog.json'));
const paths=catalog.repositories.flatMap(e=>[e.lockfile,e.inventory]);
before(()=>{
  artifacts=fs.mkdtempSync(path.join(os.tmpdir(),'preagent-reconstructed-artifacts-'));
  for(const e of catalog.repositories){
    const dest=path.join(artifacts,e.artifact);
    fs.mkdirSync(dest,{recursive:true});
    fs.copyFileSync(path.join(original,e.lockfile),path.join(dest,e.id+'-Cargo.lock'));
    fs.copyFileSync(path.join(original,e.inventory),path.join(dest,e.id+'.json'));
  }
});
after(()=>{if(artifacts)fs.rmSync(artifacts,{recursive:true,force:true});});
function run(cwd,action,source=artifacts){return spawnSync(process.execPath,[path.join(cwd,'locks/lock-snapshots.cjs'),action,...(action==='materialize'?[source]:[])],{encoding:'utf8'});}
function fixture(t,all=true){const dir=fs.mkdtempSync(path.join(os.tmpdir(),'preagent-snapshots-'));t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));for(const rel of ['locks/lock-snapshots.cjs','locks/catalog.json','candidates.json',...(all?paths:[])]){const dst=path.join(dir,rel);fs.mkdirSync(path.dirname(dst),{recursive:true});fs.copyFileSync(path.join(original,rel),dst);}return dir;}
function assertExact(dir){for(const rel of paths)assert.deepEqual(fs.readFileSync(path.join(dir,rel)),fs.readFileSync(path.join(original,rel)),rel);}
test('bootstrap all 12 verified snapshots into empty destination',t=>{const d=fixture(t,false);assert.equal(run(d,'materialize').status,0);assertExact(d);assert.equal(run(d,'check').status,0);});
test('repeat on committed snapshots is a no-op, including mtime',t=>{const d=fixture(t);const before=paths.map(p=>fs.statSync(path.join(d,p)).mtimeNs??fs.statSync(path.join(d,p)).mtimeMs);assert.equal(run(d,'materialize').status,0);assert.equal(run(d,'materialize').status,0);assertExact(d);assert.deepEqual(paths.map(p=>fs.statSync(path.join(d,p)).mtimeNs??fs.statSync(path.join(d,p)).mtimeMs),before);});
test('one missing snapshot is filled without changing existing ones',t=>{const d=fixture(t);const missing=path.join(d,paths[0]);fs.unlinkSync(missing);assert.equal(run(d,'materialize').status,0);assertExact(d);});
test('mismatching existing snapshot is refused before filling missing ones',t=>{const d=fixture(t);const missing=path.join(d,paths[0]),bad=path.join(d,paths.at(-1));fs.unlinkSync(missing);fs.appendFileSync(bad,'tampered');const before=fs.readFileSync(bad);const r=run(d,'materialize');assert.notEqual(r.status,0);assert.match(r.stderr,/refusing to overwrite existing snapshot/);assert.equal(fs.existsSync(missing),false);assert.deepEqual(fs.readFileSync(bad),before);});
test('changed source artifact fails verification before any write',t=>{const d=fixture(t,false),source=fs.mkdtempSync(path.join(os.tmpdir(),'preagent-artifacts-'));t.after(()=>fs.rmSync(source,{recursive:true,force:true}));fs.cpSync(artifacts,source,{recursive:true});const e=catalog.repositories.at(-1);fs.appendFileSync(path.join(source,e.artifact,e.id+'-Cargo.lock'),'tampered');const r=run(d,'materialize',source);assert.notEqual(r.status,0);assert.match(r.stderr,/invalid artifact SHA-256/);assert.ok(paths.every(p=>!fs.existsSync(path.join(d,p))));});
test('symlink destination is refused even when target bytes match',t=>{const d=fixture(t);const target=path.join(d,paths[0]);fs.unlinkSync(target);fs.symlinkSync(path.join(original,paths[0]),target);const r=run(d,'materialize');assert.notEqual(r.status,0);assert.match(r.stderr,/refusing to overwrite existing snapshot/);assert.ok(fs.lstatSync(target).isSymbolicLink());});
