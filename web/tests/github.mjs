import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'

export async function checkGitHub({post,dashboard,send,file,logs}){
  const token = 'github_pat_only_a_fake_value'
  const request = (action,value,headers={}) => post({'content-type':'application/json',...headers},'/github',JSON.stringify({action,value}))
  assert.deepEqual((await dashboard()).repositories,[])
  for (const headers of [{host:'other'}, {origin:'https://other.test'}, {'x-xsrf-token':'bad'}]) {
    assert.equal((await request('enable','org/sample',headers)).status,403)
  }
  await request('enable','other/../repo')
  assert.deepEqual((await dashboard()).repositories,[])
  assert.equal((await request('enable','org/sample')).status,303)
  const [repo]=(await dashboard()).repositories
  assert.equal(repo.active,true)
  await request('verify',repo.id)
  assert.match((await dashboard()).githubMessage,/token/)
  await request('disable',repo.id)
  await request('verify',repo.id,{authorization:'Bearer '+token})
  const disabled=await dashboard()
  assert.equal(disabled.repositories[0].active,false)
  assert.match(disabled.githubMessage,/active repository/)
  const sbom=await send('/sbom?scan=1')
  assert.equal(sbom.status,200)
  for(const output of [readFileSync(file),JSON.stringify(disabled),logs(),sbom.body]){
    assert.equal(output.includes(token),false)
  }
}
