import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import Ajv from 'ajv'
import addFormats from 'ajv-formats'

const schema = name => JSON.parse(readFileSync(new URL(`./cyclonedx-1.6/${name}.schema.json`, import.meta.url)))
// Draft 7 treats formats as annotations. StackLens exports neither email nor IRI fields.
const ajv = new Ajv({ strict: false, formats: { 'iri-reference': true, 'idn-email': true } })
addFormats(ajv)
ajv.addSchema(schema('jsf-0.82')).addSchema(schema('spdx'))
const validate = ajv.compile(schema('bom-1.6'))

export async function checkSbom(send, db) {
  async function download(id) {
    const response = await send('/sbom?scan=' + id)
    assert.equal(response.status, 200)
    assert.match(response.headers['content-type'], /^application\/vnd\.cyclonedx\+json/)
    assert.equal(response.headers['content-disposition'], `attachment; filename="stacklens-device-scan-${id}.cdx.json"`)
    assert.match(response.headers['cache-control'], /no-store/)
    assert.doesNotMatch(response.body, /Users|sensitive-user|private-token|example\.org|\/brew|\/manual|auth\.json|\.npmrc/)
    const doc = JSON.parse(response.body)
    assert.ok(validate(doc), ajv.errorsText(validate.errors))
    assert.equal(doc.specVersion, '1.6')
    assert.equal(doc.bomFormat, 'CycloneDX')
    assert.equal(new Set(doc.components.map(c => c['bom-ref'])).size, doc.components.length)
    return doc.components
  }
  assert.equal((await send('/sbom?scan=3', { host: 'example.org' })).status, 403)
  assert.equal((await send('/sbom?scan=3', { origin: 'https://example.org' })).status, 403)
  for (const path of ['/sbom', '/sbom?scan=-1', '/sbom?scan=abc']) {
    assert.equal((await send(path)).status, 400)
  }
  assert.equal((await send('/sbom?scan=999')).status, 404)
  assert.deepEqual((await download(2)).map(c => c.purl), ['pkg:generic/apple/macos@15.1'])
  assert.deepEqual((await download(3)).map(c => c.purl), ['pkg:brew/composer@2.8.1', 'pkg:composer/composer/composer@2.8.1'])
  assert.ok((await download(5)).some(c => c.purl === 'pkg:brew/php%408.3@8.3.2'))
  db.exec(`INSERT INTO os_scans(source, unix_seconds, outcome) VALUES
        ('sensitive-user', 500, 'unsupported'), ('sensitive-user', 600, 'unsupported');
    INSERT INTO collections(id,scan_id,source) VALUES (909,7,'global/npm'), (910,7,'global/composer');
    INSERT INTO global_packages(collection_id,manager,environment,name,version,path,evidence) VALUES
        (909,'npm','/Users/sensitive-user/one','@scope/tool','1.0.2','/Users/sensitive-user/one/tool','private-token'),
        (909,'npm','/Users/sensitive-user/two','@scope/tool','1.0.2','/Users/sensitive-user/two/tool','.npmrc'),
        (910,'composer','/Users/sensitive-user','vendor/tool',NULL,'/Users/sensitive-user/tool','auth.json'),
        (910,'composer','/Users/sensitive-user','https://private-token@example.org', 'dev-/Users/sensitive-user','/Users/sensitive-user/tool','private-token');
    INSERT INTO collection_gaps(collection_id,path,reason) VALUES (909,'/Users/sensitive-user/failure','unreadable');`)
  const before = db.prepare('PRAGMA data_version').get().data_version
  assert.deepEqual(await download(6), [])
  const items = await download(7)
  assert.deepEqual(items.map(c => c.purl), ['pkg:npm/%40scope/tool@1.0.2','pkg:npm/%40scope/tool@1.0.2','pkg:composer/vendor/tool',undefined])
  assert.equal('version' in items[2], false)
  assert.deepEqual(await download(7), items)
  assert.equal(db.prepare('PRAGMA data_version').get().data_version, before)
  assert.equal(db.prepare('SELECT COUNT(*) AS n FROM os_scans').get().n, 7)
}
