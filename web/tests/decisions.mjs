import assert from 'node:assert/strict'

export async function checkDecisions({ post, dashboard, db, stop, start, hit, advisory, feed }) {
  const decide = async changes => {
    const body = JSON.stringify({scan:hit.scan,generation:hit.generation,path:hit.path,advisory:advisory.id,
      status:'planned',reason:'fixture', ...changes})
    const response = await post({'content-type':'application/json'}, '/decisions', body)
    assert.equal(response.status,303)
    return dashboard()
  }
  for (const bad of [{status:'invalid'}, {status:'accepted'}, {status:'accepted',reason:'  ',review:'2099-01-01'},
      {status:'accepted',review:'2000-02-02'}, {path:'/wrong'}, {advisory:'GHSA-other'}, {generation:'1'}, {scan:'3'}]) {
    const result = await decide(bad)
    assert.equal(result.decisionFailed,true)
    assert.deepEqual(result.checks.decisions, [])
    assert.doesNotMatch(result.decisionMessage, /Decision saved/)
  }
  feed[0].vulnerabilities[0].vulnerable_version_range = '>=2.0.0,<2.9.0'
  feed[0].vulnerabilities[0].patched_versions = '2.9.0'
  db.prepare("UPDATE catalogs SET payload=? WHERE id='composer'").run(Buffer.from(JSON.stringify(feed)))
  const statuses = ['open','investigating','planned','accepted','false_positive','done']
  for (const status of statuses) {
    const result = await decide({status,review:status==='accepted'?'2099-01-01':null})
    assert.match(result.decisionMessage, /Decision saved/)
    assert.equal(result.decisionFailed,false)
    const replay = await decide({status,review:status==='accepted'?'2099-01-01':null})
    assert.deepEqual(replay.checks.decisions,result.checks.decisions)
  }
  await stop()
  await start()
  const history = (await dashboard()).checks
  assert.deepEqual(history.decisions.map(d=>d.status),statuses.toReversed())
  assert.ok(history.decisions.every(d=>d.path===hit.path && d.reason==='fixture'))
  assert.equal(history.composer[0].findings[0].id,advisory.id)
  assert.equal(history.composer[1].status,'Affected')
  for (const [reason,review] of [['first','2099-01-01'],['edited','2099-01-01'],['edited','2099-01-02']]) {
    const result = await decide({status:'accepted',reason,review})
    assert.equal(result.checks.decisions[0].reason,reason)
    assert.equal(result.checks.decisions[0].review,review)
    assert.deepEqual(result.checks.priorities.find(i=>i.path===hit.path && i.advisory===advisory.id).hold,{reason,review})
  }
  const reopened = await decide({status:'open'})
  assert.equal(reopened.checks.decisions[0].status,'open')
  assert.equal(reopened.checks.priorities.some(i=>i.hold),false)
  const closed = await decide({status:'done'})
  assert.equal(closed.checks.decisions.length,11)
  db.exec("CREATE TRIGGER reject_decision BEFORE INSERT ON decisions BEGIN SELECT RAISE(ABORT,'full'); END")
  const refused = await decide({})
  assert.deepEqual(refused.checks.decisions,closed.checks.decisions)
  assert.match(refused.decisionMessage,/Could not save/)
  db.exec(`INSERT INTO composer_editions SELECT generation,payload FROM catalogs WHERE id='composer';
    INSERT INTO composer_points VALUES(5,2);
    UPDATE catalogs SET generation=3 WHERE id='composer';`)
  const sameScan = (await dashboard()).checks.rechecks
  assert.deepEqual(sameScan.map(c=>c.observations[0].status),['Upstream match','Upstream match'])
  assert.deepEqual(sameScan[0].observations.map(o=>o.generation), ['3','2'])

  // History should link two observations without transferring a user's PHAR decision.
  db.exec(`INSERT INTO composer_editions SELECT generation,payload FROM catalogs WHERE id='composer';
    INSERT INTO composer_points VALUES(5,3);
    INSERT INTO os_scans(id,source,unix_seconds,outcome) VALUES(6,'fixture',800,'unsupported');
    INSERT INTO collections(id,scan_id,source) VALUES(1001,6,'homebrew/composer'),(1002,6,'manual/composer');
    INSERT INTO assets(collection_id,name,path,version,evidence,installation,prefix,formula)
      SELECT 1001,name,'/brew/updated/composer','2.9.0',evidence,installation,prefix,formula FROM assets WHERE collection_id=905
      UNION ALL SELECT 1002,name,path,version,evidence,installation,prefix,formula FROM assets WHERE collection_id=906;`)
  const current = (await dashboard()).checks
  assert.deepEqual(current.rechecks.map(c=>c.observations[0].status),['Fixed version verified','Upstream match'])
  assert.equal(current.decisions[0].status, 'done')
  assert.equal(current.decisions[0].path, current.rechecks[1].observations[0].path)
  assert.equal(current.rechecks[0].observations[0].version, '2.9.0')
  assert.equal(current.rechecks[0].observations[1].version, '2.8.2')
  db.exec('DELETE FROM os_scans WHERE id=6')
}
