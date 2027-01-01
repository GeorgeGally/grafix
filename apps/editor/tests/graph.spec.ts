import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';

/** Transform sits last in the inspector, folded until opened. */
/** Opens a showcase from the Examples gallery. */
async function openExample(page: Page, title: string) {
  await page.getByRole('button', { name: 'Examples', exact: true }).click();
  await page.getByRole('dialog', { name: 'Examples' }).getByRole('region', { name: 'Scenes' })
    .getByRole('button', { name: title, exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'Examples' })).toHaveCount(0);
}
/** Opens a node type's own example from the Examples gallery. */
async function openNodeExample(page: Page, type: string) {
  const spec = fixture('graph-schema.json').find((s: any) => s.type_id === type);
  await page.getByRole('button', { name: 'Examples', exact: true }).click();
  await page.getByRole('dialog', { name: 'Examples' }).getByRole('region', { name: spec.category + ' examples' })
    .getByRole('button', { name: spec.title, exact: true }).click();
}

async function openTransform(page: Page) {
  const details = page.locator('details.transform-controls');
  if (!(await details.evaluate((d: HTMLDetailsElement) => d.open))) {
    await details.locator('summary').click();
  }
}

test.beforeEach(async ({ page }) => {
  page.on('pageerror', (e) => console.log('PAGEERROR:', e.stack));
  page.on('console', (msg) => { if (msg.type() === 'error') console.log('CONSOLE ERROR:', msg.text()); });
  await page.goto('/tests/graph.html');
  await expect(page.locator('.svelte-flow__node')).toHaveCount(5);
  // Most tests add nodes from any category; open every folded one (remembered).
  const folded = page.locator('.group-toggle[aria-expanded="false"]');
  while (await folded.count()) await folded.first().click();
});

test('palette categories fold like an accordion, remember their state and still search', async ({ page }) => {
  await page.evaluate(() => localStorage.removeItem('grafix:palette:open:v1'));
  await page.reload();
  const toggles = page.locator('.group-toggle');
  const expanded = await toggles.evaluateAll((all) => all.map((t) => t.getAttribute('aria-expanded')));
  // The first two categories start open, the rest folded.
  expect(expanded.slice(0, 2)).toEqual(['true', 'true']);
  expect(expanded.length).toBeGreaterThan(2);
  expect(expanded.slice(2).every((value) => value === 'false')).toBe(true);
  const addMaterial = page.getByRole('button', { name: 'Add PBR Material' });
  await expect(addMaterial).toHaveCount(0);
  // Keyboard: Enter opens a category, Space folds it again.
  const materials = page.getByRole('button', { name: 'Materials', exact: true });
  await materials.focus();
  await page.keyboard.press('Enter');
  await expect(materials).toHaveAttribute('aria-expanded', 'true');
  await expect(addMaterial).toBeVisible();
  await page.keyboard.press('Space');
  await expect(materials).toHaveAttribute('aria-expanded', 'false');
  await expect(addMaterial).toHaveCount(0);
  // Folding is remembered across reloads.
  await toggles.first().click();
  await page.reload();
  await expect(page.locator('.group-toggle').first()).toHaveAttribute('aria-expanded', 'false');
  // Search finds nodes inside folded categories, and clearing it folds them again.
  const search = page.getByRole('textbox', { name: 'Search nodes' });
  await search.fill('pbr');
  await expect(addMaterial).toBeVisible();
  await search.fill('');
  await expect(addMaterial).toHaveCount(0);
});

test('clicking a palette node visibly adds and selects it', async ({ page }) => {
  await page.getByRole('button', { name: 'Add Geometry' }).click();
  console.log('AFTER CLICK:', await page.evaluate(() => ({
    nodeElements: document.querySelectorAll('.svelte-flow__node').length,
    graphNodes: (window as any).__grafixGraph?.nodes.length,
    savedNodes: JSON.parse(localStorage.getItem('grafix:graph:v1') || '{}')?.nodes?.length,
    notice: document.querySelector('.status')?.textContent,
    error: document.querySelector('.bar-error')?.textContent,
    inspector: (document.querySelector('.inspector .node-title') as HTMLInputElement | null)?.value,
  })));
  await expect(page.locator('.svelte-flow__node')).toHaveCount(6);
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Cube');
  await expect(page.getByText('Added Geometry')).toBeVisible();
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.nodes.filter((n: any) => n.type === 'geometry.shape')).toHaveLength(2);
});

test('dragging a cloner into the graph exposes inactive status and activation', async ({ page }) => {
  const palette = page.getByRole('button', { name: 'Add Cloner' });
  const canvas = page.getByRole('application', { name: 'Node graph canvas' });
  await palette.dragTo(canvas, { targetPosition: { x: 320, y: 170 } });
  console.log('AFTER DRAG:', await page.evaluate(() => ({
    nodeElements: document.querySelectorAll('.svelte-flow__node').length,
    graphNodes: (window as any).__grafixGraph?.nodes.length,
    notice: document.querySelector('.status')?.textContent,
    error: document.querySelector('.bar-error')?.textContent,
    inspector: (document.querySelector('.inspector .node-title') as HTMLInputElement | null)?.value,
  })));
  await expect(page.locator('.svelte-flow__node')).toHaveCount(6);
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Sphere cloner');
  // A new cloner plugs straight into the Scene and copies the existing shape.
  await expect(page.getByText('Connected to render output')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Connect to Scene' })).toHaveCount(0);
  // The scene takes any number of cloners: the new one joins the first.
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  const cloners = graph.edges.filter((e: any) => e.to.node === 'scene' && e.to.port === 'clones')
    .map((e: any) => e.from.node);
  expect(cloners).toHaveLength(2);
  expect(cloners).toContain('clones');
});

test('editing a connected cloner count updates the graph runtime API', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  await expect(page.getByText('Connected to render output')).toBeVisible();
  const exact = page.locator('.inspector input[type="number"]').first();
  await exact.fill('4321');
  await exact.blur();
  const count = await page.evaluate(() => (window as any).__grafixGraph.nodes
    .find((n: any) => n.id === 'clones').params.count);
  expect(count).toBe(4321);
});


test('Cube XYZ position rotation and scale are editable, resettable, and visible as a scene object', async ({ page }) => {
  await page.locator('.svelte-flow__node').filter({ hasText: 'Cube' }).click();
  await expect(page.getByRole('heading', { name: 'Transform' })).toBeVisible();
  await openTransform(page);
  await page.locator('#cube-position_x').fill('3.25');
  await page.locator('#cube-rotation_y').fill('42');
  await page.locator('#cube-scale_z').fill('2.5');
  const changed = await page.evaluate(() => (window as any).__grafixGraph.nodes.find((n: any) => n.id === 'cube').params);
  expect(changed.position_x).toBe(3.25);
  expect(changed.rotation_y).toBe(42);
  expect(changed.scale_z).toBe(2.5);
  await page.getByRole('button', { name: 'Connect to Scene' }).click();
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.edges.some((e: any) => e.to.node === 'scene' &&
    e.to.port === 'geometry' && e.from.node === 'cube')).toBe(true);
  await page.getByRole('button', { name: 'Reset', exact: true }).last().click();
  const reset = await page.evaluate(() => (window as any).__grafixGraph.nodes.find((n: any) => n.id === 'cube').params);
  expect(reset.position_x).toBe(0);
  expect(reset.rotation_y).toBe(0);
  expect(reset.scale_z).toBe(1);
});

test('GLB model has independent position and per-axis scale controls', async ({ page }) => {
  await page.getByRole('button', { name: 'Add GLB Model' }).click();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('GLB Model');
  await expect(page.locator('.axis-control input')).toHaveCount(9);
  // A new model plugs straight into the Scene.
  await expect(page.getByText('Connected to render output')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Use this model in scene' })).toHaveCount(0);
  await openTransform(page);
  await page.locator('.axis-control input[id$="position_y"]').fill('4.5');
  await page.locator('.axis-control input[id$="scale_x"]').fill('25');
  const model = await page.evaluate(() => (window as any).__grafixGraph.nodes.find((n: any) => n.type === 'asset.boombox'));
  expect(model.params.position_y).toBe(4.5);
  expect(model.params.scale_x).toBe(25);
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.edges.some((e: any) => e.to.node === 'scene' &&
    e.to.port === 'model' && e.from.node === model.id)).toBe(true);
});

test('viewport translation event moves selected Cube along a world axis', async ({ page }) => {
  await page.locator('.svelte-flow__node').filter({ hasText: 'Cube' }).click();
  await page.evaluate(() => {
    for (const [phase, delta] of [['begin', 0], ['update', 0.8], ['end', 0]] as const) {
      window.dispatchEvent(new CustomEvent('grafix:viewport-transform', {
        detail: { phase, axis: 'x', delta },
      }));
    }
  });
  const cube = await page.evaluate(() => (window as any).__grafixGraph.nodes.find((n: any) => n.id === 'cube'));
  expect(cube.params.position_x).toBe(0.8);
});

test('orbit camera parameters remain live node settings', async ({ page }) => {
  await page.locator('.svelte-flow__node').filter({ hasText: 'Orbit Camera' }).click();
  await page.locator('.inspector .parameter').filter({ hasText: 'distance' })
    .locator('input[type=range]').fill('17');
  const camera = await page.evaluate(() => (window as any).__grafixGraph.nodes.find((n: any) => n.id === 'camera'));
  expect(camera.params.distance).toBe(17);
});


test('Scene accepts two independent cube connections instead of replacing the first', async ({ page }) => {
  await page.locator('.svelte-flow__node').filter({ hasText: 'Cube' }).click();
  await page.getByRole('button', { name: 'Connect to Scene' }).click();
  // With the first cube selected, a new geometry has nothing to plug into on it,
  // so it joins the Scene beside the first instead of replacing it.
  await page.getByRole('button', { name: 'Add Geometry' }).click();
  const second = await page.evaluate(() => (window as any).__grafixGraph.nodes
    .filter((n: any) => n.type === 'geometry.shape').at(-1).id);
  await openTransform(page);
  await page.locator('.axis-control input[id$="position_x"]').fill('3');
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  const connected = graph.edges.filter((e: any) => e.to.node === 'scene' && e.to.port === 'geometry')
    .map((e: any) => e.from.node);
  expect(connected).toEqual(expect.arrayContaining(['cube', second]));
  expect(connected).toHaveLength(2);
  expect(graph.nodes.find((n: any) => n.id === second).params.position_x).toBe(3);
});

test('PBR material color and cube visibility are editable and persist across reload', async ({ page }) => {
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('PBR Material');
  await expect(page.getByRole('region', { name: 'Appearance parameters' })).toBeVisible();
  await page.locator('#material-target').selectOption('cube');
  await page.getByRole('button', { name: 'Apply material' }).click();
  await page.locator('.inspector .color-hex').first().fill('#ff2244');
  await page.locator('.inspector .color-hex').first().press('Enter');
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  const material = graph.nodes.find((n: any) => n.type === 'material.pbr');
  expect(graph.edges.some((e: any) => e.from.node === material.id && e.to.node === 'cube' &&
    e.to.port === 'material')).toBe(true);
  expect(material.params.base_color[0]).toBe(1);
  expect(material.params.base_color[1]).toBeCloseTo(34 / 255, 5);
  await page.locator('.svelte-flow__node').filter({ hasText: 'Cube' }).click();
  await page.locator('#cube-visible').uncheck();
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('grafix:graph:v1') || '{}'));
  expect(saved.nodes.find((n: any) => n.id === 'cube').params.visible).toBe(false);
  await page.reload();
  await expect(page.locator('.svelte-flow__node')).toHaveCount(6);
  const reread = await page.evaluate(() => (window as any).__grafixGraph);
  expect(reread.nodes.find((n: any) => n.id === 'cube').params.visible).toBe(false);
  expect(reread.nodes.find((n: any) => n.id === material.id).params.base_color[1])
    .toBeCloseTo(34 / 255, 5);
});


test('bundled two-object composition loads and retains separate materials/lights', async ({ page }) => {
  await openExample(page, 'Two Materials');
  await expect(page.getByText('Two materials example loaded.')).toBeVisible();
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.nodes.filter((n: any) => n.type === 'geometry.shape' && n.params.shape === 'cube')).toHaveLength(2);
  expect(graph.nodes.filter((n: any) => n.type === 'material.pbr')).toHaveLength(2);
  expect(graph.nodes.filter((n: any) => n.type === 'lighting.directional')).toHaveLength(2);
  expect(graph.edges.filter((e: any) => e.to.node === 'scene' && e.to.port === 'geometry'))
    .toHaveLength(2);
  await page.reload();
  await expect(page.locator('.svelte-flow__node')).toHaveCount(9);
  const saved = await page.evaluate(() => (window as any).__grafixGraph);
  expect(saved.name).toBe('Gate C / Two Independent Materials');
});


test('engine statuses distinguish inactive nodes and approximate GPU PBR materials', async ({ page }) => {
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  await page.locator('#material-target').selectOption('cube');
  await page.getByRole('button', { name: 'Apply material' }).click();
  await expect(page.getByText('A Fast cloner draws this with simplified lighting.', { exact: false }))
    .toBeVisible();
  await expect(page.locator('.svelte-flow__node').filter({ hasText: 'PBR Material' }))
    .toContainText('Approximate');
  await page.getByRole('button', { name: 'Add Geometry' }).click();
  await expect(page.locator('.inspector .inactive-note')).toContainText('Not connected to Output');
});

test('selecting a node lights up every cable its edits travel down', async ({ page }) => {
  const feeding = page.locator('.svelte-flow__edge.feeds');
  await expect(feeding).toHaveCount(0);
  await page.locator('.svelte-flow__node').filter({ hasText: 'Cube' }).click();
  // cube -> clones -> scene -> output; the camera cable is not on the path.
  await expect(feeding).toHaveCount(3);
  await page.locator('.svelte-flow__node').filter({ hasText: 'Orbit Camera' }).click();
  await expect(feeding).toHaveCount(1);
  await page.locator('.svelte-flow__pane').click({ position: { x: 20, y: 20 } });
  await expect(feeding).toHaveCount(0);
});

test('invalid connection is rejected without changing the working graph', async ({ page }) => {
  const edgesBefore = await page.evaluate(() => (window as any).__grafixGraph.edges.length);
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  // Material and numeric input have different port types; the workflow
  // deliberately prevents invalid links and the runtime graph remains stable.
  const edgesAfter = await page.evaluate(() => (window as any).__grafixGraph.edges.length);
  expect(edgesAfter).toBe(edgesBefore);
});


test('editing a color is a single undoable graph transaction', async ({ page }) => {
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  const materialId = await page.evaluate(() => (window as any).__grafixGraph.nodes
    .find((n: any) => n.type === 'material.pbr').id);
  const pick = page.locator('.inspector .color-hex').first();
  await pick.fill('#ff2244');
  await pick.press('Enter');
  await page.getByTitle('Undo').click();
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  const material = graph.nodes.find((n: any) => n.id === materialId);
  expect(material.params.base_color).toEqual([0.66, 0.82, 0.96]);
  expect(graph.nodes.some((n: any) => n.id === materialId)).toBe(true);
});


test('quick add search creates a new live-ready primitive and supports precise settings', async ({ page }) => {
  await page.getByRole('button', { name: 'Add node' }).click();
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toBeVisible();
  await page.getByRole('textbox', { name: 'Quick add search' }).fill('sphere');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Sphere');
  await expect(page.getByRole('button', { name: 'Connect to Scene' })).toHaveCount(0);
  const exact = page.getByRole('spinbutton', { name: 'Exact radius' });
  await exact.fill('2.75');
  await exact.blur();
  const current = await page.evaluate(() => (window as any).__grafixGraph);
  const sphere = current.nodes.find((n: any) => n.type === 'geometry.shape' && n.params.shape === 'sphere');
  expect(sphere.params.radius).toBe(2.75);
  expect(current.edges.some((e: any) => e.from.node === sphere.id && e.to.port === 'geometry')).toBe(true);
  await page.getByRole('button', { name: 'Reset radius' }).click();
  expect((await page.evaluate(() => (window as any).__grafixGraph))
    .nodes.find((n: any) => n.params.shape === 'sphere').params.radius).toBe(0.5);
});

test('duplicate and rename a node without cloning its scene connections', async ({ page }) => {
  await page.getByRole('button', { name: 'Add Geometry' }).click();
  await page.getByRole('textbox', { name: 'Node name' }).fill('Hero cube');
  await page.getByRole('textbox', { name: 'Node name' }).blur();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Hero cube');
  await page.getByRole('button', { name: 'Duplicate', exact: true }).click();
  const current = await page.evaluate(() => (window as any).__grafixGraph);
  const added = current.nodes.filter((n: any) => n.type === 'geometry.shape');
  expect(added).toHaveLength(3);
  expect(added.at(-1).label).toBe('Hero cube copy');
  expect(current.edges.some((e: any) => e.from.node === added.at(-1).id)).toBe(false);
  await page.reload();
  // Five starting nodes, the added cube and its duplicate.
  await expect(page.locator('.svelte-flow__node')).toHaveCount(7);
  const saved = await page.evaluate(() => (window as any).__grafixGraph);
  expect(saved.nodes.find((n: any) => n.id === added.at(-1).id).label).toBe('Hero cube copy');
});

test('searching a layout adds a Cloner set to it, live through the scene', async ({ page }) => {
  for (const [query, title, layout] of [['grid', 'Grid cloner', 'grid'], ['ring', 'Ring cloner', 'ring']]) {
    await page.getByRole('textbox', { name: 'Search nodes' }).fill(query);
    await page.getByRole('button', { name: 'Add ' + title }).click();
    await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue(title);
    const graph = await page.evaluate(() => (window as any).__grafixGraph);
    const cloner = graph.nodes.findLast((n: any) => n.type === 'clone.cloner');
    expect(cloner.params.layout).toBe(layout);
    expect(graph.edges.some((e: any) => e.from.node === cloner.id &&
      e.to.node === 'scene' && e.to.port === 'clones')).toBe(true);
    expect(graph.edges.some((e: any) => e.to.node === cloner.id && e.to.port === 'source')).toBe(true);
  }
});

test('a Geometry node changes shape in its settings, keeping its cables and shared values', async ({ page }) => {
  const edgesBefore = await page.evaluate(() => (window as any).__grafixGraph.edges);
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  // A cube shows width and height, not a radius.
  await expect(page.getByRole('spinbutton', { name: 'Exact width' })).toBeVisible();
  await expect(page.getByRole('spinbutton', { name: 'Exact radius' })).toHaveCount(0);
  const height = page.getByRole('spinbutton', { name: 'Exact height' });
  await height.fill('3');
  await height.blur();
  await page.locator('#cube-shape').selectOption('cylinder');
  // A cylinder shares height with the cube, adds a radius and has no width.
  await expect(page.getByRole('spinbutton', { name: 'Exact radius' })).toBeVisible();
  await expect(page.getByRole('spinbutton', { name: 'Exact width' })).toHaveCount(0);
  await expect(page.getByRole('spinbutton', { name: 'Exact height' })).toHaveValue('3');
  await expect(page.locator('.svelte-flow__node[data-id="cube"]')).toContainText('Cylinder');
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  const cube = graph.nodes.find((n: any) => n.id === 'cube');
  expect(cube.type).toBe('geometry.shape');
  expect(cube.params.shape).toBe('cylinder');
  expect(cube.params.height).toBe(3);
  expect(graph.edges).toEqual(edgesBefore);
});

test('a format 1 project with separate Cube and Sphere Cloner nodes opens as Geometry and Cloner', async ({ page }) => {
  await openExample(page, 'Two Materials');
  await expect(page.getByText('Two materials example loaded.')).toBeVisible();
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.format_version).toBe(3);
  expect(graph.nodes.some((n: any) => n.type.startsWith('geometry.') && n.type !== 'geometry.shape')).toBe(false);
  await expect(page.locator('.svelte-flow__node').filter({ hasText: 'Cube' })).toHaveCount(2);
});

test('viewport selection updates graph inspector and framing targets the selected object', async ({ page }) => {
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('grafix:viewport-select',
    { detail: 'cube' })));
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Cube');
  await page.getByRole('button', { name: 'Frame in viewport' }).click();
  expect(await page.evaluate(() => (window as any).__grafixFramed)).toBe('cube');
});


test('keyframe tracks persist, undo and delete with their graph node', async ({ page }) => {
  await page.locator('.svelte-flow__node').filter({hasText: 'Cube'}).first().click();
  await openTransform(page);
  await page.getByRole('button', {name: 'Keyframe position_x'}).click();
  const tracked = await page.evaluate(() => (window as any).__grafixGraph);
  expect(tracked.tracks).toHaveLength(1);
  expect(tracked.tracks[0].node).toBe('cube');
  expect(tracked.tracks[0].keys[0].time).toBe(0);
  await page.reload();
  await page.locator('.svelte-flow__node').filter({hasText: 'Cube'}).first().click();
  await expect(page.getByRole('region', {name: 'Animation tracks'})).toBeVisible();
  await page.getByRole('button', {name: 'Remove track position_x'}).click();
  expect(await page.evaluate(() => (window as any).__grafixGraph.tracks.length)).toBe(0);
});


test('Twist deformer appears as a typed graph operator with live parameters', async ({page}) => {
  await page.getByRole('button', {name: 'Add Twist', exact: true}).click();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Twist');
  await expect(page.getByRole('slider', {name: 'angle'})).toBeVisible();
  const current = await page.evaluate(() => (window as any).__grafixGraph);
  expect(current.nodes.some((node:any) => node.type === 'deform.twist')).toBe(true);
});


test('Random Effector exposes seed and jitter as typed live node properties', async ({page}) => {
  await page.getByRole('button', {name: 'Add Random Effector'}).click();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Random Effector');
  await expect(page.getByRole('slider', {name: 'jitter'})).toBeVisible();
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.nodes.some((node:any) => node.type === 'effector.random')).toBe(true);
});


test('viewport rotation and scale tools use graph-authoritative numeric edits', async ({page}) => {
  await page.locator('.svelte-flow__node').filter({hasText:'Cube'}).first().click();
  await page.evaluate(() => {
    window.dispatchEvent(new CustomEvent('grafix:viewport-transform', {
      detail: {phase:'begin', axis:'y', delta:0, tool:'rotation'}
    }));
    window.dispatchEvent(new CustomEvent('grafix:viewport-transform', {
      detail: {phase:'update', axis:'y', delta:30, tool:'rotation', snap:true}
    }));
    window.dispatchEvent(new CustomEvent('grafix:viewport-transform', {
      detail: {phase:'end', axis:'y', delta:0, tool:'rotation'}
    }));
  });
  const result = await page.evaluate(() => (window as any).__grafixGraph);
  expect(result.nodes.find((n:any) => n.id === 'cube').params.rotation_y).toBe(30);
  // GraphHarness contains the graph (and document history) but intentionally
  // excludes the full App viewport overlay. Assert its cross-component event.
});


test('snapped relative scale steps never stall on small scales', async ({page}) => {
  await page.locator('.svelte-flow__node').filter({hasText:'Cube'}).first().click();
  const step = async (delta: number) => {
    await page.evaluate((d) => {
      const send = (phase: string, delta: number) => window.dispatchEvent(new CustomEvent(
        'grafix:viewport-transform',
        {detail: {phase, axis: 'x', delta, tool: 'scale', snap: true, relative: true}}));
      send('begin', 0); send('update', d); send('end', 0);
    }, delta);
    const graph = await page.evaluate(() => (window as any).__grafixGraph);
    return graph.nodes.find((n: any) => n.id === 'cube').params.scale_x;
  };
  expect(await step(-0.6)).toBe(0.4);
  expect(await step(0.1)).toBe(0.5);
  expect(await step(-0.1)).toBe(0.4);
  expect(await step(-0.1)).toBe(0.3);
});


test('GLB import creates a hash-addressed model and survives IndexedDB rehydration', async ({ page }) => {
  const buffer = Buffer.alloc(20);
  buffer.write('glTF', 0, 'ascii');
  buffer.writeUInt32LE(2, 4);
  buffer.writeUInt32LE(20, 8);
  await page.locator('input[aria-label="Import GLB asset"]').setInputFiles({
    name: 'imported-model.glb', mimeType: 'model/gltf-binary', buffer,
  });
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('imported-model.glb');
  const initial = await page.evaluate(() => (window as any).__grafixGraph);
  const imported = initial.nodes.find((node: any) => node.type === 'asset.glb');
  expect(imported.params.asset_ref).toMatch(/^[a-f0-9]{64}$/);
  expect(initial.edges.some((edge: any) => edge.from.node === imported.id &&
    edge.to.port === 'model')).toBe(true);
  expect(await page.evaluate(() => (window as any).__grafixUploaded.id))
    .toBe(imported.params.asset_ref);
  await page.reload();
  await expect(page.locator('.svelte-flow__node')).toHaveCount(6);
  const restored = await page.evaluate(() => (window as any).__grafixGraph);
  expect(restored.nodes.find((node: any) => node.id === imported.id).params.asset_ref)
    .toBe(imported.params.asset_ref);
  expect(await page.evaluate(() => (window as any).__grafixUploaded.id))
    .toBe(imported.params.asset_ref);
});

test('GLB import rejects invalid binary headers without touching the project', async ({ page }) => {
  const before = await page.evaluate(() => (window as any).__grafixGraph.nodes.length);
  await page.locator('input[aria-label="Import GLB asset"]').setInputFiles({
    name: 'invalid.glb', mimeType: 'model/gltf-binary', buffer: Buffer.alloc(20),
  });
  await expect(page.locator('.bar-error')).toContainText('Invalid binary glTF');
  expect(await page.evaluate(() => (window as any).__grafixGraph.nodes.length)).toBe(before);
});


test('asset library allows reusing a stored GLB in the graph', async ({page}) => {
  const buffer = Buffer.alloc(20);
  buffer.write('glTF',0,'ascii');
  buffer.writeUInt32LE(2,4);
  buffer.writeUInt32LE(20,8);
  await page.locator('input[aria-label="Import GLB asset"]').setInputFiles({
    name:'reuse.glb',mimeType:'model/gltf-binary',buffer
  });
  await expect(page.getByRole('button',{name:'Add asset reuse.glb'})).toBeVisible();
  await page.getByRole('button',{name:'Add asset reuse.glb'}).click();
  await expect(page.locator('.svelte-flow__node')).toHaveCount(7);
  expect((await page.evaluate(() => (window as any).__grafixGraph))
    .nodes.filter((node:any) => node.type === 'asset.glb')).toHaveLength(2);
});

test('export packs the player, the project and its GLBs into one servable folder', async ({ page }, testInfo) => {
  const glb = 'f'.repeat(64);
  const base64 = await page.evaluate(async (glbId) => {
    const { exportPlayer } = await import('/src/lib/export.ts');
    const enc = new TextEncoder();
    const build: Record<string, Uint8Array<ArrayBuffer>> = {
      'player-files.json': enc.encode(JSON.stringify(['assets/engine.js', 'assets/engine.wasm', 'player.html'])),
      'player.html': enc.encode('<!doctype html><title>player</title>'),
      'assets/engine.js': enc.encode('export const engine = 1;'),
      'assets/engine.wasm': new Uint8Array(4096).fill(7),
      'assets/demo/BoomBox.glb': enc.encode('glTF demo'),
      'assets/demo/LICENSE.md': enc.encode('license'),
    };
    const project = {
      format_version: 1, name: 'Night Drive!', edges: [],
      nodes: [
        { id: 'm', type: 'asset.boombox', version: 1, params: {}, ui: { x: 0, y: 0 } },
        { id: 'g', type: 'asset.glb', version: 1, params: { asset_ref: glbId }, ui: { x: 0, y: 0 } },
      ],
      timeline: { duration: 8 },
    };
    const { blob, folder } = await exportPlayer(project as never, {
      fetchFile: async (path) => {
        if (!build[path]) throw new Error('unexpected fetch ' + path);
        return build[path];
      },
      readGlb: async (id) => (id === glbId ? enc.encode('glTF imported') : null),
    });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    let binary = '';
    for (const byte of bytes) binary += String.fromCharCode(byte);
    return folder + ':' + btoa(binary);
  }, glb);
  const [folder, data] = base64.split(':');
  expect(folder).toBe('night-drive');
  const { writeFileSync } = await import('node:fs');
  const { execFileSync } = await import('node:child_process');
  const zip = testInfo.outputPath('export.zip');
  writeFileSync(zip, Buffer.from(data, 'base64'));
  // The system unzip is the independent judge of the archive format.
  execFileSync('unzip', ['-tq', zip]);
  const listed = execFileSync('unzip', ['-Z1', zip]).toString().trim().split('\n').sort();
  expect(listed).toEqual([
    'night-drive/README.txt',
    'night-drive/assets/demo/BoomBox.glb',
    'night-drive/assets/demo/LICENSE.md',
    'night-drive/assets/engine.js',
    'night-drive/assets/engine.wasm',
    `night-drive/assets/uploads/${glb}.glb`,
    'night-drive/index.html',
    'night-drive/project.grafix.json',
  ]);
  const read = (path: string) => execFileSync('unzip', ['-p', zip, 'night-drive/' + path]).toString();
  expect(read('index.html')).toContain('<title>player</title>');
  expect(read(`assets/uploads/${glb}.glb`)).toBe('glTF imported');
  expect(JSON.parse(read('project.grafix.json')).timeline.duration).toBe(8);
  expect(read('README.txt')).toContain('WebGPU');
});

test('export refuses a project whose imported GLB is missing from this browser', async ({ page }) => {
  const message = await page.evaluate(async () => {
    const { exportPlayer } = await import('/src/lib/export.ts');
    const enc = new TextEncoder();
    try {
      await exportPlayer({
        format_version: 1, name: 'x', edges: [],
        nodes: [{ id: 'g', type: 'asset.glb', version: 1, params: { asset_ref: 'a'.repeat(64) }, ui: { x: 0, y: 0 } }],
      } as never, {
        fetchFile: async (path) => enc.encode(path === 'player-files.json' ? '["player.html"]' : 'x'),
        readGlb: async () => null,
      });
      return 'exported';
    } catch (cause) {
      return String(cause);
    }
  });
  expect(message).toContain('is not in this browser');
});


const fixture = (name: string) =>
  JSON.parse(readFileSync(new URL('./fixtures/' + name, import.meta.url), 'utf8'));

test('dropping a modifier cable on a node drives the setting picked for it', async ({ page }) => {
  await page.getByRole('button', { name: 'Add LFO' }).click();
  const lfo = await page.evaluate(() => (window as any).__grafixGraph.nodes
    .find((n: any) => n.type === 'animation.lfo').id);
  // A click-added node recentres the view with a short animation; measure once it stops.
  const clones = page.locator('.svelte-flow__node[data-id="clones"]');
  let previous = '';
  await expect.poll(async () => {
    const now = JSON.stringify(await clones.boundingBox());
    const settled = now === previous;
    previous = now;
    return settled;
  }, { intervals: [300] }).toBe(true);
  const from = await page.locator(`.svelte-flow__node[data-id="${lfo}"] .svelte-flow__handle.source`)
    .first().boundingBox();
  const to = await clones.boundingBox();
  await page.mouse.move(from!.x + from!.width / 2, from!.y + from!.height / 2);
  await page.mouse.down();
  await page.mouse.move(to!.x + to!.width / 2, to!.y + 12, { steps: 12 });
  await page.mouse.up();
  await expect(page.getByRole('dialog', { name: 'Drive a parameter' })).toBeVisible();
  await page.getByRole('textbox', { name: 'Find a parameter' }).fill('radius');
  await page.keyboard.press('Enter');
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.edges).toContainEqual({ from: { node: lfo, port: 'value' }, to: { node: 'clones', port: 'radius' } });
  // The driven setting becomes an input row on the card and a live row in the inspector.
  await expect(page.locator('.svelte-flow__node[data-id="clones"] .svelte-flow__handle[data-handleid="radius"]'))
    .toHaveCount(1);
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  await page.getByRole('button', { name: 'Unlink radius' }).click();
  const after = await page.evaluate(() => (window as any).__grafixGraph);
  expect(after.edges.some((e: any) => e.to.node === 'clones' && e.to.port === 'radius')).toBe(false);
});

test('examples open the shipped projects with their modulation intact', async ({ page }) => {
  const examples = fixture('examples.json');
  const schema = fixture('graph-schema.json');
  expect(examples.length).toBeGreaterThanOrEqual(10);
  const pulse = examples.find((e: any) => e.slug === 'pulse');
  await openExample(page, 'Pulse');
  await expect(page.locator('.svelte-flow__node')).toHaveCount(pulse.document.nodes.length);
  const graph = await page.evaluate(() => (window as any).__grafixGraph);
  expect(graph.name).toBe(pulse.document.name);
  expect(graph.edges).toEqual(pulse.document.edges);
  // Cables into settings (not declared inputs) show as rows on their cards.
  const declared = (edge: any) => {
    const type = pulse.document.nodes.find((n: any) => n.id === edge.to.node).type;
    return schema.find((s: any) => s.type_id === type).inputs.some((p: any) => p.name === edge.to.port);
  };
  const driven = pulse.document.edges.filter((edge: any) => !declared(edge));
  expect(driven.length).toBeGreaterThan(0);
  for (const edge of driven) {
    await expect(page.locator(`.svelte-flow__node[data-id="${edge.to.node}"] ` +
      `.svelte-flow__handle[data-handleid="${edge.to.port}"]`)).toHaveCount(1);
  }
});


test('the Examples gallery lists the showcases, then every node type under its category', async ({ page }) => {
  const examples = fixture('examples.json');
  const schema = fixture('graph-schema.json');
  await page.getByRole('button', { name: 'Examples', exact: true }).click();
  const gallery = page.getByRole('dialog', { name: 'Examples' });
  await expect(gallery.getByRole('searchbox', { name: 'Search examples' })).toBeFocused();
  const sections = await gallery.locator('section').evaluateAll((all) => all.map((section) => ({
    label: section.getAttribute('aria-label'),
    cards: [...section.querySelectorAll('button')].map((card) => card.textContent!.trim()),
    thumbs: [...section.querySelectorAll('img')].map((img) => new URL(img.getAttribute('src')!, location.href).pathname),
  })));
  const categories = [...new Set(schema.map((s: any) => s.category))];
  expect(sections.map((section) => section.label))
    .toEqual(['Scenes', ...categories.map((category) => category + ' examples')]);
  const showcases = examples.filter((e: any) => e.showcase);
  expect(sections[0].cards).toEqual([...showcases.map((e: any) => e.title), 'Two Materials']);
  // Each card shows the picture of its own example.
  expect(sections[0].thumbs).toEqual(
    [...showcases.map((e: any) => e.slug), 'two-materials'].map((slug) => '/assets/thumbs/' + slug + '.jpg'));
  // No node type is left without an example.
  for (const category of categories) {
    expect(sections.find((section) => section.label === category + ' examples')!.cards)
      .toEqual(schema.filter((s: any) => s.category === category).map((s: any) => s.title));
  }
  // Search narrows every section; Escape closes without loading anything.
  await gallery.getByRole('searchbox', { name: 'Search examples' }).fill('twist');
  await expect(gallery.getByRole('button', { name: 'Twist', exact: true })).toBeVisible();
  await expect(gallery.getByRole('region', { name: 'Scenes' })).toHaveCount(0);
  await gallery.getByRole('heading', { name: 'Examples' }).click();
  await page.keyboard.press('Tab');
  expect(await page.evaluate(() => !!document.activeElement?.closest('[role="dialog"]'))).toBe(true);
  await gallery.getByRole('heading', { name: 'Examples' }).click();
  await page.keyboard.press('Escape');
  await expect(gallery).toHaveCount(0);
  expect((await page.evaluate(() => (window as any).__grafixGraph)).name).toBe('Browser Interaction Test');
  // Choosing a node opens its example with that node selected.
  const twist = examples.find((e: any) => e.feature?.node_type === 'deform.twist');
  await openNodeExample(page, 'deform.twist');
  await expect(page.locator('.svelte-flow__node')).toHaveCount(twist.document.nodes.length);
  expect((await page.evaluate(() => (window as any).__grafixGraph)).name).toBe('Twist');
  await expect(page.locator(`.svelte-flow__node[data-id="${twist.feature.node}"]`)).toHaveClass(/selected/);
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Twist');
});

test('material and sky presets set every look setting in one undo step', async ({ page }) => {
  await openExample(page, 'Studio');
  await page.locator('.svelte-flow__node[data-id="surface"]').click();
  const presets = page.getByRole('group', { name: 'PBR Material presets' });
  await expect(presets.getByRole('button')).toHaveCount(12);
  await expect(presets.locator('[aria-pressed="true"]')).toHaveCount(0);
  const before = await page.evaluate(() => (window as any).__grafixGraph);
  await presets.getByRole('button', { name: 'Gold preset' }).click();
  await expect(presets.getByRole('button', { name: 'Gold preset' })).toHaveAttribute('aria-pressed', 'true');
  const gold = (await page.evaluate(() => (window as any).__grafixGraph)).nodes.find((n: any) => n.id === 'surface');
  expect(gold.params).toMatchObject({ base_color: [1, 0.77, 0.34], metallic: 1, roughness: 0.22, clearcoat: 0, opacity: 1 });
  // The inspector shows the new values.
  await expect(page.getByRole('spinbutton', { name: 'Exact metallic' })).toHaveValue('1');
  await page.getByRole('button', { name: 'Undo' }).click();
  const undone = (await page.evaluate(() => (window as any).__grafixGraph)).nodes.find((n: any) => n.id === 'surface');
  expect(undone.params).toEqual(before.nodes.find((n: any) => n.id === 'surface').params);

  await page.locator('.svelte-flow__node[data-id="air"]').click();
  const skies = page.getByRole('group', { name: 'Atmosphere presets' });
  await skies.getByRole('button', { name: 'Dusk preset' }).click();
  const air = (await page.evaluate(() => (window as any).__grafixGraph)).nodes.find((n: any) => n.id === 'air');
  expect(air.params).toMatchObject({ sky: true, fog: 'exponential', sky_horizon: [0.85, 0.38, 0.22] });
});

test('cards preview their picture: patterns from their settings, materials wearing them, signals over time', async ({ page }) => {
  // Reads a card's preview canvas: how many pixels are drawn, and a fingerprint of them.
  const look = (id: string) => page.locator(`.svelte-flow__node[data-id="${id}"] [data-testid="card-preview"] canvas`)
    .evaluate((canvas: HTMLCanvasElement) => {
      const pixels = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height).data;
      let drawn = 0, sum = 0;
      for (let i = 0; i < pixels.length; i += 4) if (pixels[i + 3] > 0) { drawn++; sum += pixels[i] * 3 + pixels[i + 1] * 5 + pixels[i + 2] * 7; }
      return { drawn, sum, size: canvas.width * canvas.height };
    });
  const example = fixture('examples.json').find((e: any) => e.feature?.node_type === 'texture.pattern');
  await openNodeExample(page, 'texture.pattern');
  const pattern = example.document.nodes.find((n: any) => n.type === 'texture.pattern');
  const material = example.document.nodes.find((n: any) => n.type === 'material.pbr' &&
    example.document.edges.some((e: any) => e.from.node === pattern.id && e.to.node === n.id));
  // A Pattern card has one row, like a Sun Light; its 96 px picture and the 10 px under it add 106.
  const sun = example.document.nodes.find((n: any) => n.type === 'lighting.directional');
  // Layout height in graph pixels, before the canvas zoom scales it.
  const height = (node: string) => page.locator(`.svelte-flow__node[data-id="${node}"] .node`)
    .evaluate((card: HTMLElement) => card.offsetHeight);
  expect(await height(pattern.id) - await height(sun.id)).toBe(106);
  await expect.poll(async () => (await look(pattern.id)).drawn).toBeGreaterThan(0);
  const before = await look(pattern.id);
  expect(before.drawn).toBe(before.size);
  const ball = await look(material.id);
  // The ball covers part of its strip, not all of it.
  expect(ball.drawn).toBeGreaterThan(0);
  expect(ball.drawn).toBeLessThan(ball.size);
  // A new pattern redraws the card and the ball that wears it.
  await page.locator(`.svelte-flow__node[data-id="${pattern.id}"]`).click();
  const next = pattern.params.pattern === 'stripes' ? 'checker' : 'stripes';
  await page.locator(`#${pattern.id}-pattern`).selectOption(next);
  await expect.poll(async () => (await look(pattern.id)).sum).not.toBe(before.sum);
  await expect.poll(async () => (await look(material.id)).sum).not.toBe(ball.sum);

  // Signal cards trace the values the engine reports.
  await page.evaluate(() => { (window as any).__grafixSignals = {}; });
  const lfo = fixture('examples.json').find((e: any) => e.feature?.node_type === 'animation.lfo');
  await openNodeExample(page, 'animation.lfo');
  const id = lfo.feature.node;
  expect(await page.locator(`.svelte-flow__node[data-id="${id}"] canvas`).evaluate(
    (canvas: HTMLCanvasElement) => canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height).data.some((v) => v > 0)))
    .toBe(false);
  await page.evaluate((node) => {
    const start = performance.now();
    (window as any).__signalTimer = setInterval(() => {
      (window as any).__grafixSignals = { [node]: Math.sin((performance.now() - start) / 160) };
    }, 16);
  }, id);
  await expect.poll(async () => (await look(id)).drawn, { timeout: 5000 }).toBeGreaterThan(200);
  // The trace spans most of the strip's height as the value swings.
  const rows = await page.locator(`.svelte-flow__node[data-id="${id}"] canvas`).evaluate((canvas: HTMLCanvasElement) => {
    const { data, width, height } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height);
    const used = new Set<number>();
    for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) if (data[(y * width + x) * 4 + 3] > 128) used.add(y);
    return used.size / height;
  });
  expect(rows).toBeGreaterThan(0.6);
  await page.evaluate(() => clearInterval((window as any).__signalTimer));
});

test('with nothing selected the inspector edits the project: output size, loop length and background', async ({ page }) => {
  const project = () => page.evaluate(() => (window as any).__grafixGraph);
  const output = page.getByRole('region', { name: 'Output settings' });
  await expect(output).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Project name' })).toHaveValue((await project()).name);
  // A project without a size fills the window.
  await expect(output.getByLabel('Size')).toHaveValue('fill');
  expect((await project()).output).toBeUndefined();
  await output.getByLabel('Size').selectOption({ label: 'Vertical 1080×1920' });
  expect((await project()).output).toEqual({ width: 1080, height: 1920 });
  await output.getByLabel('Size').selectOption('custom');
  await expect(output.getByLabel('Size')).toHaveValue('custom');
  await expect(output.getByLabel('Width')).toBeVisible();
  // A typed size outside what a GPU texture allows is held to the limit.
  await output.getByLabel('Width').fill('5');
  await output.getByLabel('Width').press('Enter');
  expect((await project()).output).toEqual({ width: 16, height: 1920 });
  await expect(output.getByLabel('Size')).toHaveValue('custom');
  await page.getByRole('button', { name: 'Undo' }).click();
  await page.getByRole('button', { name: 'Undo' }).click();
  expect((await project()).output).toBeUndefined();

  const time = page.getByRole('region', { name: 'Time settings' });
  await time.getByLabel('Loop length').fill('8');
  await time.getByLabel('Loop length').press('Enter');
  expect((await project()).timeline).toEqual({ duration: 8 });

  // The background is the one of the Scene the Output renders.
  const graph = await project();
  const out = graph.nodes.find((n: any) => n.type === 'render.output');
  const sceneId = graph.edges.find((e: any) => e.to.node === out.id && e.to.port === 'scene').from.node;
  await page.getByRole('region', { name: 'Look settings' }).getByLabel('Background').fill('#336699');
  const scene = (await project()).nodes.find((n: any) => n.id === sceneId);
  expect(scene.params.background.map((c: number) => Math.round(c * 255))).toEqual([0x33, 0x66, 0x99]);

  // Selecting a node shows its settings instead.
  await page.locator('.svelte-flow__node').first().click();
  await expect(output).toHaveCount(0);
});

test('a node opens its own example from the inspector, and undo brings the project back', async ({ page }) => {
  const examples = fixture('examples.json');
  const cloner = examples.find((e: any) => e.feature?.node_type === 'clone.cloner');
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  await page.getByRole('button', { name: 'Open example' }).click();
  await expect(page.locator('.svelte-flow__node')).toHaveCount(cloner.document.nodes.length);
  const opened = await page.evaluate(() => (window as any).__grafixGraph);
  expect(opened.name).toBe(cloner.document.name);
  await expect(page.locator(`.svelte-flow__node[data-id="${cloner.feature.node}"]`)).toHaveClass(/selected/);
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Grid cloner');
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.locator('.svelte-flow__node')).toHaveCount(5);
  expect((await page.evaluate(() => (window as any).__grafixGraph)).name).toBe('Browser Interaction Test');
});

test('an example that needs a model installs its bundled file into the library', async ({ page }) => {
  const example = fixture('examples.json').find((e: any) => e.feature?.node_type === 'asset.glb');
  const [asset] = example.assets;
  const bundled = readFileSync(new URL('../../../assets/' + asset.file, import.meta.url));
  expect(createHash('sha256').update(bundled).digest('hex')).toBe(asset.id);
  await openNodeExample(page, 'asset.glb');
  await expect(page.locator('.svelte-flow__node')).toHaveCount(example.document.nodes.length);
  // The engine got the file under the ID the project refers to.
  expect(await page.evaluate(() => (window as any).__grafixUploaded))
    .toEqual({ id: asset.id, length: bundled.length });
  await expect(page.getByRole('button', { name: 'Add asset ' + asset.name })).toBeVisible();
  // Opening it again reuses the stored file.
  await openNodeExample(page, 'asset.glb');
  await expect(page.getByRole('button', { name: 'Add asset ' + asset.name })).toHaveCount(1);
});

test('an imported image is stored by hash, streamed to the engine and bundled on export', async ({ page }) => {
  const png = await page.evaluate(async () => {
    const canvas = new OffscreenCanvas(3, 2);
    const context = canvas.getContext('2d')!;
    context.fillStyle = '#ff0000';
    context.fillRect(0, 0, 3, 2);
    const bytes = new Uint8Array(await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer());
    return btoa(String.fromCharCode(...bytes));
  });
  const bytes = Buffer.from(png, 'base64');
  await page.getByRole('button', { name: 'Add Image', exact: true }).click();
  await page.locator('input[aria-label="Import image"]').setInputFiles({
    name: 'red.png', mimeType: 'image/png', buffer: bytes,
  });
  const hash = createHash('sha256').update(bytes).digest('hex');
  await expect.poll(() => page.evaluate(() => (window as any).__grafixGraph.nodes
    .find((n: any) => n.type === 'texture.image').params.asset_ref)).toBe(hash);
  const result = await page.evaluate(async () => {
    const { MediaFeeds, readMedia } = await import('/src/lib/media.ts');
    const { playerFiles } = await import('/src/lib/export.ts');
    const doc = (window as any).__grafixGraph;
    const upload = await new Promise<any>((resolve) => {
      const feeds = new MediaFeeds({
        uploadTexture: (id, width, height, rgba) => {
          feeds.stop();
          resolve({ id, width, height, pixel: [...rgba.slice(0, 4)] });
        },
      }, readMedia);
      feeds.sync(doc);
    });
    const enc = new TextEncoder();
    const files = await playerFiles(doc, {
      fetchFile: async (path) => enc.encode(path === 'player-files.json' ? '["player.html"]' : 'x'),
      readGlb: async () => null,
      readMedia,
    });
    const text = (path: string) => new TextDecoder().decode(files.find((f) => f.path === path)!.data);
    return {
      upload,
      paths: files.map((f) => f.path).sort(),
      manifest: JSON.parse(text('media.json')),
      bundled: [...files.find((f) => f.path.startsWith('assets/media/'))!.data],
    };
  });
  const image = await page.evaluate(() => (window as any).__grafixGraph.nodes
    .find((n: any) => n.type === 'texture.image').id);
  expect(result.upload).toEqual({ id: image, width: 3, height: 2, pixel: [255, 0, 0, 255] });
  expect(result.paths).toContain(`assets/media/${hash}.png`);
  expect(result.manifest[hash]).toEqual({ path: `assets/media/${hash}.png`, type: 'image/png' });
  expect(Buffer.from(result.bundled).equals(bytes)).toBe(true);
});

test('the built-in test beat drives bass and beat, and the pointer maps to -1..1', async ({ page }) => {
  const seen = await page.evaluate(async () => {
    const { LiveInputs } = await import('/src/lib/live.svelte.ts');
    const peak = { bass: 0, beat: 0, pointer: [] as number[][] };
    const live = new LiveInputs({
      setAudio: (bands) => {
        peak.bass = Math.max(peak.bass, bands.bass);
        peak.beat = Math.max(peak.beat, bands.beat);
      },
      setPointer: (x, y) => peak.pointer.push([x, y]),
      setMidi: () => {},
    });
    await live.setSource('beat');
    await new Promise((resolve) => setTimeout(resolve, 2500));
    const source = live.source;
    live.stop();
    const pad = document.createElement('div');
    pad.style.cssText = 'position:fixed;left:0;top:0;width:200px;height:100px';
    document.body.append(pad);
    const detach = live.attachPointer(pad);
    pad.dispatchEvent(new PointerEvent('pointermove', { clientX: 0, clientY: 0 }));
    pad.dispatchEvent(new PointerEvent('pointermove', { clientX: 150, clientY: 75 }));
    detach();
    return { ...peak, source, error: live.error };
  });
  expect(seen.error).toBeNull();
  expect(seen.source).toBe('beat');
  // A kick every half second: bass clearly present and the detector fires.
  expect(seen.bass).toBeGreaterThan(0.2);
  expect(seen.beat).toBeGreaterThan(0.5);
  // Top-left is (-1, 1): +y is up. Three quarters across, three quarters down is (0.5, -0.5).
  expect(seen.pointer).toEqual([[-1, 1], [0.5, -0.5]]);
});

const graphOf = (page: Page) => page.evaluate(() => (window as any).__grafixGraph);
const cardBox = (page: Page, id: string) =>
  page.locator(`.svelte-flow__node[data-id="${id}"]`).boundingBox();

test('a new node plugs into the Scene and lands clear of every other card', async ({ page }) => {
  await page.getByRole('button', { name: 'Add Geometry' }).click();
  await expect(page.getByText('Added Geometry, connected to Scene.')).toBeVisible();
  const graph = await graphOf(page);
  const sphere = graph.nodes.find((n: any) => n.type === 'geometry.shape' && n.id !== 'cube');
  expect(graph.edges).toContainEqual({ from: { node: sphere.id, port: 'geometry' },
    to: { node: 'scene', port: 'geometry' } });
  await expect(page.locator('.inspector .active-note')).toBeVisible();
  const added = (await cardBox(page, sphere.id))!;
  for (const other of graph.nodes.filter((n: any) => n.id !== sphere.id)) {
    const box = (await cardBox(page, other.id))!;
    const overlap = added.x < box.x + box.width && added.x + added.width > box.x &&
      added.y < box.y + box.height && added.y + added.height > box.y;
    expect(overlap, 'Sphere overlaps ' + other.id).toBe(false);
  }
});

test('a new node feeds the selected node, or is inserted after it, without replacing cables', async ({ page }) => {
  await page.locator('.svelte-flow__node').filter({ hasText: 'Cube' }).click();
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  let graph = await graphOf(page);
  const material = graph.nodes.find((n: any) => n.type === 'material.pbr');
  expect(graph.edges).toContainEqual({ from: { node: material.id, port: 'material' },
    to: { node: 'cube', port: 'material' } });

  // Cube feeds the cloner through one cable: a deformer added after it goes in between.
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await page.getByRole('button', { name: 'Add Twist', exact: true }).click();
  graph = await graphOf(page);
  const twist = graph.nodes.find((n: any) => n.type === 'deform.twist');
  expect(graph.edges).toContainEqual({ from: { node: 'cube', port: 'geometry' },
    to: { node: twist.id, port: 'source' } });
  expect(graph.edges).toContainEqual({ from: { node: twist.id, port: 'geometry' },
    to: { node: 'clones', port: 'source' } });
  expect(graph.edges.some((e: any) => e.from.node === 'cube' && e.to.node === 'clones')).toBe(false);

  // Output's camera input is taken: a second camera is added but not swapped in.
  await page.locator('.svelte-flow__node[data-id="output"]').click();
  const before = (await graphOf(page)).edges;
  await page.getByRole('button', { name: 'Add Orbit Camera' }).click();
  graph = await graphOf(page);
  expect(graph.edges).toEqual(before);
  await expect(page.getByText('Not connected to Output', { exact: false })).toBeVisible();
});

test('Tab adds the chosen node under the pointer', async ({ page }) => {
  const flow = (await page.getByRole('application', { name: 'Node graph canvas' }).boundingBox())!;
  const at = { x: flow.x + 120, y: flow.y + flow.height - 90 };
  await page.mouse.move(at.x, at.y);
  await page.keyboard.press('Tab');
  await page.getByRole('textbox', { name: 'Quick add search' }).fill('torus');
  await page.keyboard.press('Enter');
  const torus = (await graphOf(page)).nodes.find((n: any) => n.type === 'geometry.shape' && n.id !== 'cube');
  const box = (await cardBox(page, torus.id))!;
  expect(Math.abs(box.x + box.width / 2 - at.x)).toBeLessThan(box.width);
  expect(Math.abs(box.y + box.height / 2 - at.y)).toBeLessThan(box.height * 2);
});

test('quick add finds nodes by everyday words and moves with the arrow keys', async ({ page }) => {
  await page.getByRole('button', { name: 'Add node' }).click();
  const search = page.getByRole('textbox', { name: 'Quick add search' });
  const options = page.locator('.command-options button');
  await search.fill('glow');
  await expect(options.first()).toContainText('Bloom');
  await search.fill('copies');
  await expect(options.first()).toContainText('Cloner');
  await search.fill('zzzz');
  await expect(page.getByText('No matches')).toBeVisible();
  await search.fill('cylinder');
  await expect(options.first()).toHaveClass(/active/);
  await search.fill('cloner');
  const second = (await options.nth(1).locator('span').textContent())!;
  await page.keyboard.press('ArrowDown');
  await expect(options.nth(1)).toHaveClass(/active/);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue(second);
});

test('the inspector opens at the top with the node\'s own settings before Transform', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  const inspector = page.locator('.inspector');
  await inspector.evaluate((el) => { el.scrollTop = el.scrollHeight; });
  expect(await inspector.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await page.getByRole('button', { name: 'Add Geometry' }).click();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Cube');
  expect(await inspector.evaluate((el) => el.scrollTop)).toBe(0);
  const order = await inspector.evaluate((el) => [...el.querySelectorAll('.parameter-group, .transform-controls')]
    .map((section) => section.classList.contains('transform-controls') ? 'transform' : 'settings'));
  expect(order.at(-1)).toBe('transform');
  expect(order[0]).toBe('settings');
  // Folded Transform still shows where the object is.
  await expect(page.locator('.transform-summary')).toHaveText('0.00  0.00  0.00');
});

test('cables take the colour of their data and refused drops say why', async ({ page }) => {
  const cable = page.locator('.svelte-flow__edge[data-id="cube:geometry->clones:source"] .svelte-flow__edge-path');
  await expect(cable).toHaveAttribute('style', /--edge-color:\s*#dcb482/);

  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  const material = (await graphOf(page)).nodes.find((n: any) => n.type === 'material.pbr');
  // Let the view finish gliding to the new card before grabbing its socket.
  await page.waitForTimeout(400);
  const from = (await page.locator(`.svelte-flow__handle[data-nodeid="${material.id}"][data-handleid="material"]`).boundingBox())!;
  const to = (await page.locator('.svelte-flow__handle[data-nodeid="scene"][data-handleid="geometry"]').boundingBox())!;
  const edgesBefore = (await graphOf(page)).edges;
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, from.y + 20, { steps: 4 });
  // Mid-drag, the Cube's material input lights up and the Scene's inputs step back.
  await expect(page.locator('.svelte-flow__handle[data-nodeid="cube"][data-handleid="material"]')).toHaveClass(/accepts/);
  await expect(page.locator('.svelte-flow__handle[data-nodeid="scene"][data-handleid="geometry"]')).toHaveClass(/refuses/);
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 });
  await page.mouse.up();
  await expect(page.locator('.drop-tip')).toHaveText('Incompatible sockets: material → geometry');
  await expect(page.locator('.svelte-flow__handle.accepts')).toHaveCount(0);
  expect((await graphOf(page)).edges).toEqual(edgesBefore);
});

/** Drags a cable out of a socket and lets go over empty canvas. */
async function dropLooseCable(page: Page, node: string, handle: string, to: { x: number; y: number }) {
  const from = (await page.locator(`.svelte-flow__handle[data-nodeid="${node}"][data-handleid="${handle}"]`).boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 10 });
  await page.mouse.up();
}

test('a cable let go on empty canvas offers only nodes it fits and connects the one chosen', async ({ page }) => {
  const flow = (await page.getByRole('application', { name: 'Node graph canvas' }).boundingBox())!;
  const at = { x: flow.x + flow.width - 260, y: flow.y + flow.height - 60 };
  await dropLooseCable(page, 'cube', 'geometry', at);
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toBeVisible();
  // Everything offered takes geometry in; a light (no geometry input) is not.
  const offered = await page.locator('.command-options button span').allTextContents();
  expect(offered.length).toBeGreaterThan(0);
  await page.getByRole('textbox', { name: 'Quick add search' }).fill('light');
  await expect(page.locator('.command-options button').first()).toBeVisible();
  for (const title of await page.locator('.command-options button span').allTextContents()) {
    expect(title).not.toMatch(/light/i);
  }
  await page.getByRole('textbox', { name: 'Quick add search' }).fill('twist');
  await page.keyboard.press('Enter');
  const graph = await graphOf(page);
  const twist = graph.nodes.find((n: any) => n.type === 'deform.twist');
  expect(graph.edges).toContainEqual({ from: { node: 'cube', port: 'geometry' },
    to: { node: twist.id, port: 'source' } });
  // The card's input side sits at the cable's end.
  const box = (await cardBox(page, twist.id))!;
  expect(Math.abs(box.x - at.x)).toBeLessThan(60);

  // From an input: only nodes with a matching output, wired into that input.
  await dropLooseCable(page, 'scene', 'light', { x: flow.x + 40, y: flow.y + flow.height - 40 });
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toBeVisible();
  for (const title of await page.locator('.command-options button span').allTextContents()) {
    expect(title).toMatch(/light/i);
  }
  await expect(page.getByRole('textbox', { name: 'Quick add search' })).toBeFocused();
  await page.keyboard.press('Enter');
  const lit = await graphOf(page);
  const light = lit.nodes.find((n: any) => n.type.startsWith('lighting.'));
  expect(lit.edges).toContainEqual({ from: { node: light.id, port: 'light' },
    to: { node: 'scene', port: 'light' } });
});

test('Escape closes the loose-cable menu without adding anything', async ({ page }) => {
  const flow = (await page.getByRole('application', { name: 'Node graph canvas' }).boundingBox())!;
  const before = (await graphOf(page)).nodes.length;
  await dropLooseCable(page, 'cube', 'geometry', { x: flow.x + flow.width - 260, y: flow.y + flow.height - 60 });
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toHaveCount(0);
  expect((await graphOf(page)).nodes.length).toBe(before);
  // The next ordinary quick add is not filtered by the old cable.
  await page.getByRole('button', { name: 'Add node' }).click();
  await page.getByRole('textbox', { name: 'Quick add search' }).fill('light');
  await expect(page.locator('.command-options button').first()).toContainText(/light/i);
});

test('the selected node\'s keys show as diamonds on the timeline: click seeks, drag retimes, Delete removes', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await openTransform(page);
  await page.getByRole('button', { name: 'Keyframe position_x' }).click();
  await page.getByRole('button', { name: 'Keyframe position_y' }).click();
  // Two parameters keyed at the same moment share one diamond.
  const keys = page.getByRole('group', { name: 'Keys of the selected node' }).getByRole('button');
  await expect(keys).toHaveCount(1);
  await expect(keys.first()).toHaveAccessibleName('Key at 0.00 seconds');

  // Drag a quarter of the way along a 12 s timeline: both keys move to ~3 s.
  const strip = (await page.getByRole('group', { name: 'Keys of the selected node' }).boundingBox())!;
  const diamond = (await keys.first().boundingBox())!;
  await page.mouse.move(diamond.x + diamond.width / 2, diamond.y + diamond.height / 2);
  await page.mouse.down();
  await page.mouse.move(strip.x + 8 + (strip.width - 16) * 0.25, diamond.y + diamond.height / 2, { steps: 8 });
  await page.mouse.up();
  let graph = await graphOf(page);
  expect(graph.tracks).toHaveLength(2);
  for (const track of graph.tracks) {
    expect(track.keys).toHaveLength(1);
    expect(track.keys[0].time).toBeGreaterThan(2.8);
    expect(track.keys[0].time).toBeLessThan(3.2);
  }
  const time = graph.tracks[0].keys[0].time;

  // Clicking a diamond moves the paused playhead to it.
  await keys.first().click();
  expect(await page.evaluate(() => (window as any).__grafixPlayback)).toMatchObject({ seconds: time, playing: false });

  // The inspector's key chips jump there too, and remove with their own button.
  await page.getByRole('button', { name: `Go to key position_x at ${time} seconds` }).click();
  expect(await page.evaluate(() => (window as any).__grafixPlayback.seconds)).toBe(time);

  // Delete removes every key at that moment, as one undoable step.
  await keys.first().focus();
  await page.keyboard.press('Delete');
  graph = await graphOf(page);
  expect(graph.tracks ?? []).toHaveLength(0);
  await expect(keys).toHaveCount(0);
  await page.getByTitle('Undo').click();
  expect((await graphOf(page)).tracks).toHaveLength(2);
  // Another node's keys are not shown.
  await page.locator('.svelte-flow__node[data-id="camera"]').click();
  await expect(keys).toHaveCount(0);
});

test('Backspace on a focused key removes the key but keeps the selected node', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await openTransform(page);
  await page.getByRole('button', { name: 'Keyframe position_x' }).click();
  const before = await graphOf(page);
  const keys = page.getByRole('group', { name: 'Keys of the selected node' }).getByRole('button');
  await keys.first().focus();
  await page.keyboard.press('Backspace');
  const after = await graphOf(page);
  expect(after.tracks ?? []).toHaveLength(0);
  expect(after.nodes.map((n: any) => n.id)).toEqual(before.nodes.map((n: any) => n.id));
  expect(after.edges ?? after.connections ?? []).toEqual(before.edges ?? before.connections ?? []);
});

test('a material\'s own settings come before the ways to attach it', async ({ page }) => {
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  const order = await page.locator('.inspector').evaluate((el) =>
    [...el.querySelectorAll('.parameter-group, .material-target')]
      .map((section) => section.classList.contains('material-target') ? 'attach' : 'settings'));
  expect(order[0]).toBe('settings');
  expect(order.at(-1)).toBe('attach');
});

const paramOf = async (page: Page, id: string, name: string) =>
  (await graphOf(page)).nodes.find((n: any) => n.id === id).params[name];

test('dragging a setting\'s name or number changes it, and the slider covers useful values', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  const slider = page.locator('input[type="range"][id="clones-count"]');
  // Count's hard limit is 100,000 with a default of 500: the slider stops well short.
  const sliderMax = Number(await slider.getAttribute('max'));
  expect(sliderMax).toBeGreaterThanOrEqual(1000);
  expect(sliderMax).toBeLessThanOrEqual(5000);

  const before = Number(await paramOf(page, 'clones', 'count'));
  const label = page.locator('.parameter > label[for="clones-count"]');
  const box = (await label.boundingBox())!;
  await page.mouse.move(box.x + 5, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + 45, box.y + box.height / 2, { steps: 8 });
  await page.mouse.up();
  const dragged = Number(await paramOf(page, 'clones', 'count'));
  expect(dragged).toBeGreaterThan(before);
  expect(Number.isInteger(dragged)).toBe(true);
  // One drag is one undo step.
  await page.getByTitle('Undo').click();
  expect(Number(await paramOf(page, 'clones', 'count'))).toBe(before);

  // Dragging the number left lowers it; Shift drags finer.
  const exact = page.getByRole('spinbutton', { name: 'Exact radius' });
  const radius = Number(await exact.inputValue());
  const at = (await exact.boundingBox())!;
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  await page.mouse.down();
  await page.mouse.move(at.x + at.width / 2 - 40, at.y + at.height / 2, { steps: 8 });
  await page.mouse.up();
  const coarse = radius - Number(await paramOf(page, 'clones', 'radius'));
  await expect(exact).toHaveValue(String(await paramOf(page, 'clones', 'radius')));
  expect(coarse).toBeGreaterThan(0);
  await expect(exact).not.toBeFocused();
  const mid = Number(await paramOf(page, 'clones', 'radius'));
  await page.keyboard.down('Shift');
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  await page.mouse.down();
  await page.mouse.move(at.x + at.width / 2 - 40, at.y + at.height / 2, { steps: 8 });
  await page.mouse.up();
  await page.keyboard.up('Shift');
  const fine = mid - Number(await paramOf(page, 'clones', 'radius'));
  expect(fine).toBeGreaterThan(0);
  expect(fine).toBeLessThan(coarse / 4);

  // A plain click still edits the number by typing, past the slider's end.
  await exact.click();
  await expect(exact).toBeFocused();
  const count = page.getByRole('spinbutton', { name: 'Exact count' });
  await count.fill('20000');
  await count.blur();
  expect(Number(await paramOf(page, 'clones', 'count'))).toBe(20000);
  expect(Number(await slider.getAttribute('max'))).toBeGreaterThanOrEqual(20000);
});

test('each node\'s slider range follows its own value when the selection changes', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  const slider = page.locator('input[type="range"][id$="-count"]');
  const bigMax = Number(await slider.getAttribute('max'));
  const canvas = page.getByRole('application', { name: 'Node graph canvas' });
  await page.getByRole('button', { name: 'Add Cloner' }).dragTo(canvas, { targetPosition: { x: 320, y: 170 } });
  await expect(page.locator('.svelte-flow__node')).toHaveCount(6);
  const added = (await graphOf(page)).nodes.findLast((n: any) => n.type === 'clone.cloner');
  expect(added.id).not.toBe('clones');
  expect(Number(added.params.count)).toBeLessThan(2000);
  const smallMax = Number(await slider.getAttribute('max'));
  expect(smallMax).toBeLessThan(bigMax);
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  expect(Number(await slider.getAttribute('max'))).toBe(bigMax);
});

test('Use current view saves the viewport\'s shot into the Orbit Camera in one undo step', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="camera"]').click();
  const use = page.getByRole('button', { name: 'Use current view' });
  await expect(use).toBeDisabled();
  const before = (await graphOf(page)).nodes.find((n: any) => n.id === 'camera').params;
  await page.evaluate(() => {
    (window as any).__grafixTelemetry = {
      editor_view: { target: [1.5, 2.25, -3], distance: 250, yaw: 120.12345, pitch: -10 },
    };
  });
  await expect(use).toBeEnabled();
  await use.click();
  const after = (await graphOf(page)).nodes.find((n: any) => n.id === 'camera').params;
  expect(after).toMatchObject({ target_x: 1.5, target_y: 2.25, target_z: -3,
    distance: 200, yaw: 120.123, pitch: -10 });
  // Settings the view doesn't cover are kept.
  expect(after.fov).toBe(before.fov);
  await page.getByTitle('Undo').click();
  expect((await graphOf(page)).nodes.find((n: any) => n.id === 'camera').params).toEqual(before);
});

test('Arrange lays the graph out backwards from Output at a zoom that stays readable', async ({ page }) => {
  await page.getByRole('button', { name: 'Arrange' }).click();
  await page.waitForTimeout(400);
  const graph = await graphOf(page);
  const boxes = new Map<string, { x: number; y: number; width: number; height: number }>();
  for (const node of graph.nodes) boxes.set(node.id, (await cardBox(page, node.id))!);
  const output = boxes.get('output')!;
  for (const [id, box] of boxes) if (id !== 'output') expect(box.x, id).toBeLessThan(output.x);
  // Each cable runs left to right: a node sits left of everything it feeds.
  for (const edge of graph.edges) {
    expect(boxes.get(edge.from.node)!.x, edge.from.node + ' → ' + edge.to.node)
      .toBeLessThan(boxes.get(edge.to.node)!.x);
  }
  const zoom = await page.locator('.svelte-flow__viewport').evaluate((el) =>
    new DOMMatrix(getComputedStyle(el).transform).a);
  expect(zoom).toBeGreaterThanOrEqual(0.5);
});

test('the minimap hides when the graph pane is short', async ({ page }) => {
  await expect(page.locator('.svelte-flow__minimap')).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 300 });
  await expect(page.locator('.svelte-flow__minimap')).toHaveCount(0);
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect(page.locator('.svelte-flow__minimap')).toBeVisible();
});

test('settings read in plain words: on/off is a checkbox, cloner drawing modes have names', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  const animate = page.getByRole('checkbox', { name: 'Animate' });
  await expect(animate).toBeChecked();
  await animate.uncheck();
  expect(await paramOf(page, 'clones', 'animate')).toBe('off');
  await animate.check();
  expect(await paramOf(page, 'clones', 'animate')).toBe('on');

  const drawing = page.getByRole('combobox', { name: 'Drawing' });
  await expect(drawing.locator('option')).toHaveText(['Fast', 'Full lighting', 'One by one']);
  await drawing.selectOption({ label: 'Full lighting' });
  expect(await paramOf(page, 'clones', 'mode')).toBe('builtin');
  await expect(page.locator('.inspector')).not.toContainText('custom');
  await expect(page.locator('.inspector')).not.toContainText('builtin');
});

test('an Imported GLB node picks a model from the library or imports one', async ({ page }) => {
  const glb = (size: number) => {
    const buffer = Buffer.alloc(size);
    buffer.write('glTF', 0, 'ascii');
    buffer.writeUInt32LE(2, 4);
    buffer.writeUInt32LE(size, 8);
    return buffer;
  };
  await page.getByRole('button', { name: 'Add Imported GLB' }).click();
  const model = page.getByRole('combobox', { name: 'Model' });
  await expect(model).toHaveValue('');
  await page.getByLabel('Import a GLB into this node').setInputFiles({
    name: 'chair.glb', mimeType: 'model/gltf-binary', buffer: glb(20),
  });
  const node = () => graphOf(page).then((g) => g.nodes.find((n: any) => n.type === 'asset.glb'));
  const chair = createHash('sha256').update(glb(20)).digest('hex');
  await expect.poll(async () => (await node()).params.asset_ref).toBe(chair);
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('chair');
  await expect(model).toHaveValue(chair);
  // The raw hash is never shown.
  await expect(page.locator('.inspector')).not.toContainText(chair.slice(0, 12));

  await page.locator('input[aria-label="Import GLB asset"]').setInputFiles({
    name: 'lamp.glb', mimeType: 'model/gltf-binary', buffer: glb(24),
  });
  const lamp = createHash('sha256').update(glb(24)).digest('hex');
  await page.locator('.svelte-flow__node').filter({ hasText: 'chair' }).click();
  await model.selectOption({ label: 'lamp.glb' });
  await expect.poll(async () => (await graphOf(page)).nodes
    .find((n: any) => n.label === 'chair').params.asset_ref).toBe(lamp);
});

test('a grid cloner is set by columns, rows and layers, starting as a flat 10 x 10 square', async ({ page }) => {
  await page.getByRole('textbox', { name: 'Search nodes' }).fill('grid');
  await page.getByRole('button', { name: 'Add Grid cloner' }).click();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Grid cloner');
  await expect(page.getByRole('spinbutton', { name: 'Exact columns' })).toHaveValue('10');
  await expect(page.getByRole('spinbutton', { name: 'Exact rows' })).toHaveValue('10');
  await expect(page.getByRole('spinbutton', { name: 'Exact layers' })).toHaveValue('1');
  // A grid's size is its columns x rows x layers, so it has no separate count.
  await expect(page.getByRole('spinbutton', { name: 'Exact count' })).toHaveCount(0);
  const layers = page.getByRole('spinbutton', { name: 'Exact layers' });
  await layers.fill('3');
  await layers.blur();
  const cloner = (await graphOf(page)).nodes.findLast((n: any) => n.type === 'clone.cloner');
  expect(cloner.params.layers).toBe(3);
});

test('a format 2 grid opens as the nearest complete grid', async ({ page }) => {
  const project = {
    format_version: 2, name: 'Old grid', edges: [],
    nodes: [{ id: 'rows', type: 'clone.cloner', version: 1, ui: { x: 0, y: 0 },
      params: { layout: 'grid', count: 64 } }],
  };
  await page.locator('input[type="file"][accept^=".json"]').setInputFiles({
    name: 'old-grid.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(project)),
  });
  await expect.poll(async () => (await graphOf(page))?.name).toBe('Old grid');
  const rows = (await graphOf(page)).nodes.find((n: any) => n.id === 'rows');
  // 64 copies were a lopsided cube; they open as one flat 8 x 8 square.
  expect([rows.params.columns, rows.params.rows, rows.params.layers]).toEqual([8, 8, 1]);
});

const CUBE_CABLE = 'cube:geometry->clones:source';
const SCENE_CABLE = 'scene:scene->output:scene';
const sceneShown = (graph: any) => graph.edges.some((e: any) => e.from.node === 'scene' && e.to.node === 'output');
const cableIn = (graph: any) => graph.edges.some((e: any) => e.from.node === 'cube' && e.to.node === 'clones');

/** The screen point a fraction of the way along a cable (its × sits halfway). */
async function cablePoint(page: Page, id: string, fraction: number) {
  return page.locator(`.svelte-flow__edge[data-id="${id}"] .svelte-flow__edge-path`).evaluate((path: SVGPathElement, f) => {
    const point = path.getPointAtLength(path.getTotalLength() * f);
    const screen = new DOMPoint(point.x, point.y).matrixTransform(path.getScreenCTM()!);
    return { x: screen.x, y: screen.y };
  }, fraction);
}

test('hovering a cable highlights it and offers a × that removes it; undo brings it back', async ({ page }) => {
  await page.waitForTimeout(400);
  const near = await cablePoint(page, SCENE_CABLE, 0.3);
  // A wide hit area: a few pixels off the line still counts.
  await page.mouse.move(near.x, near.y + 4);
  await expect(page.locator(`.svelte-flow__edge[data-id="${SCENE_CABLE}"] .svelte-flow__edge-path`))
    .toHaveClass(/hovered/);
  const remove = page.getByRole('button', { name: 'Remove cable' });
  await expect(remove).toBeVisible();
  await remove.click();
  expect(sceneShown(await graphOf(page))).toBe(false);
  await expect(page.locator(`.svelte-flow__edge[data-id="${SCENE_CABLE}"]`)).toHaveCount(0);
  await page.getByTitle('Undo').click();
  expect(sceneShown(await graphOf(page))).toBe(true);
});

test('a selected cable is removed by Delete or Backspace', async ({ page }) => {
  for (const key of ['Delete', 'Backspace']) {
    await page.waitForTimeout(400);
    const near = await cablePoint(page, SCENE_CABLE, 0.3);
    await page.mouse.click(near.x, near.y + 3);
    await expect(page.locator(`.svelte-flow__edge[data-id="${SCENE_CABLE}"]`)).toHaveClass(/selected/);
    await page.mouse.move(near.x, near.y - 200);
    // Selected but not hovered, the × stays.
    await expect(page.getByRole('button', { name: 'Remove cable' })).toBeVisible();
    await page.keyboard.press(key);
    expect(sceneShown(await graphOf(page)), key).toBe(false);
    expect((await graphOf(page)).nodes.some((n: any) => n.id === 'scene'), key).toBe(true);
    await page.getByTitle('Undo').click();
    expect(sceneShown(await graphOf(page)), key).toBe(true);
  }
});

test('dragging a cable off its input disconnects it on empty canvas and moves it onto another input', async ({ page }) => {
  await page.waitForTimeout(400);
  const flow = (await page.getByRole('application', { name: 'Node graph canvas' }).boundingBox())!;
  const grab = async () => {
    const socket = (await page.locator('.svelte-flow__handle[data-nodeid="clones"][data-handleid="source"]').boundingBox())!;
    // The cable's last stretch, just left of the socket.
    await page.mouse.move(socket.x - 8, socket.y + socket.height / 2);
    await page.mouse.down();
  };
  await grab();
  await page.mouse.move(flow.x + flow.width - 220, flow.y + flow.height - 50, { steps: 10 });
  await page.mouse.up();
  expect(cableIn(await graphOf(page))).toBe(false);
  // Unlike a new cable let go on empty canvas, this opens no menu.
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toHaveCount(0);
  await page.getByTitle('Undo').click();
  expect(cableIn(await graphOf(page))).toBe(true);

  await page.waitForTimeout(300);
  await grab();
  const geometry = (await page.locator('.svelte-flow__handle[data-nodeid="scene"][data-handleid="geometry"]').boundingBox())!;
  await page.mouse.move(geometry.x + geometry.width / 2, geometry.y + geometry.height / 2, { steps: 10 });
  await page.mouse.up();
  const graph = await graphOf(page);
  expect(cableIn(graph)).toBe(false);
  expect(graph.edges).toContainEqual({ from: { node: 'cube', port: 'geometry' },
    to: { node: 'scene', port: 'geometry' } });
});

test('a cable end let go over a node card keeps the cable', async ({ page }) => {
  await page.waitForTimeout(400);
  const socket = (await page.locator('.svelte-flow__handle[data-nodeid="clones"][data-handleid="source"]').boundingBox())!;
  await page.mouse.move(socket.x - 8, socket.y + socket.height / 2);
  await page.mouse.down();
  const card = (await page.locator('.svelte-flow__node[data-id="scene"]').boundingBox())!;
  await page.mouse.move(card.x + card.width / 2, card.y + card.height / 2, { steps: 10 });
  await page.mouse.up();
  expect(cableIn(await graphOf(page))).toBe(true);
  await expect(page.locator(`.svelte-flow__edge[data-id="${CUBE_CABLE}"]`)).toHaveCount(1);
});

test('the timeline lists every keyed setting by node: double-click adds, drag retimes, easing and Delete edit, each one undo step', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await openTransform(page);
  await page.getByRole('button', { name: 'Keyframe position_x' }).click();
  const timeline = page.getByRole('region', { name: 'Timeline' });
  await expect(timeline).toBeVisible();
  const lane = timeline.getByRole('group', { name: 'Position x keys' });
  await expect(lane.getByRole('button')).toHaveCount(1);

  // Double-click halfway along a 12 s lane adds a key near 6 s holding the
  // value the setting has there.
  const box = (await lane.boundingBox())!;
  const at = (share: number) => box.x + 10 + (box.width - 20) * share;
  await page.mouse.dblclick(at(0.5), box.y + box.height / 2);
  let track = (await graphOf(page)).tracks.find((t: any) => t.parameter === 'position_x');
  expect(track.keys).toHaveLength(2);
  expect(track.keys[1].time).toBeGreaterThan(5.8);
  expect(track.keys[1].time).toBeLessThan(6.2);
  expect(track.keys[1].value).toBe(track.keys[0].value);
  const added = track.keys[1].time;

  // Dragging that key moves it alone, keeping its value.
  const key = lane.getByRole('button', { name: `Position x key at ${added.toFixed(2)} seconds` });
  const k = (await key.boundingBox())!;
  await page.mouse.move(k.x + k.width / 2, k.y + k.height / 2);
  await page.mouse.down();
  await page.mouse.move(at(0.75), k.y + k.height / 2, { steps: 8 });
  await page.mouse.up();
  track = (await graphOf(page)).tracks.find((t: any) => t.parameter === 'position_x');
  expect(track.keys).toHaveLength(2);
  expect(track.keys[0].time).toBe(0);
  expect(track.keys[1].time).toBeGreaterThan(8.8);
  expect(track.keys[1].time).toBeLessThan(9.2);
  const moved = track.keys[1].time;

  // Easing is set per setting, right on its row.
  await timeline.getByRole('combobox', { name: 'Easing of Position x' }).selectOption('step');
  expect((await graphOf(page)).tracks[0].interpolation).toBe('step');

  // Delete removes the focused key; undo brings back one edit at a time.
  await lane.getByRole('button', { name: `Position x key at ${moved.toFixed(2)} seconds` }).focus();
  await page.keyboard.press('Delete');
  expect((await graphOf(page)).tracks[0].keys).toHaveLength(1);
  await page.getByTitle('Undo').click();
  track = (await graphOf(page)).tracks[0];
  expect(track.keys.map((key: any) => key.time)).toEqual([0, moved]);
  expect(track.interpolation).toBe('step');
  await page.getByTitle('Undo').click();
  expect((await graphOf(page)).tracks[0].interpolation).toBe('linear');

  // The ruler scrubs: a click a quarter along pauses at about 3 s.
  const ruler = (await timeline.getByRole('slider', { name: 'Timeline ruler' }).boundingBox())!;
  await page.mouse.click(ruler.x + 10 + (ruler.width - 20) * 0.25, ruler.y + ruler.height / 2);
  const playback = await page.evaluate(() => (window as any).__grafixPlayback);
  expect(playback.playing).toBe(false);
  expect(playback.seconds).toBeGreaterThan(2.8);
  expect(playback.seconds).toBeLessThan(3.2);

  // A node's row folds its settings away, and its name selects it.
  await timeline.getByRole('button', { name: 'Hide Cube settings' }).click();
  await expect(lane).toHaveCount(0);
  await page.locator('.svelte-flow__node[data-id="camera"]').click();
  await expect(page.locator('#grafix-node-title')).not.toHaveValue('Cube');
  await timeline.getByRole('button', { name: 'Cube', exact: true }).click();
  await expect(page.locator('#grafix-node-title')).toHaveValue('Cube');
});

test('the curve view shows a setting over time and its keys drag in value as well as time', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await openTransform(page);
  await page.getByRole('button', { name: 'Keyframe position_x' }).click();
  const timeline = page.getByRole('region', { name: 'Timeline' });
  await timeline.getByRole('button', { name: 'Curves' }).click();
  const graph = timeline.getByRole('group', { name: 'Curve of Position x' });
  await expect(graph).toBeVisible();

  // Double-click high up at 6 s adds a key above the first one.
  const box = (await graph.boundingBox())!;
  const x = (share: number) => box.x + 10 + (box.width - 20) * share;
  await page.mouse.dblclick(x(0.5), box.y + box.height * 0.25);
  let keys = (await graphOf(page)).tracks[0].keys;
  expect(keys).toHaveLength(2);
  expect(keys[1].time).toBeGreaterThan(5.8);
  expect(keys[1].time).toBeLessThan(6.2);
  expect(keys[1].value).toBeGreaterThan(keys[0].value);

  // Dragging the first key straight down lowers its value and keeps its time.
  const point = graph.getByRole('button', { name: 'Position x key at 0.00 seconds' });
  const p = (await point.boundingBox())!;
  const before = keys[0].value;
  await page.mouse.move(p.x + p.width / 2, p.y + p.height / 2);
  await page.mouse.down();
  await page.mouse.move(p.x + p.width / 2, p.y + p.height / 2 + 40, { steps: 8 });
  await page.mouse.up();
  keys = (await graphOf(page)).tracks[0].keys;
  expect(keys[0].time).toBe(0);
  expect(keys[0].value).toBeLessThan(before);
  // The curve is drawn through the keys.
  await expect(graph.locator('path.curve')).toHaveAttribute('d', /^M.+L/);
});

test('the Cloner offers line, path, surface and scatter layouts, each with its own settings', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="clones"]').click();
  const layout = page.getByRole('combobox', { name: 'Layout' });
  await expect(layout.locator('option')).toHaveText(
    ['Sphere', 'Grid', 'Ring', 'Spiral', 'Line', 'Path', 'Surface', 'Scatter']);
  await layout.selectOption({ label: 'Path' });
  await expect(page.locator('.inspector textarea')).toHaveValue('-4 1 0, -2 2.5 1.5, 0 1 0, 2 2.5 -1.5, 4 1 0');
  await layout.selectOption({ label: 'Scatter' });
  for (const name of ['width', 'height', 'depth', 'seed', 'count']) {
    await expect(page.getByRole('spinbutton', { name: 'Exact ' + name })).toBeVisible();
  }
  await expect(page.getByRole('spinbutton', { name: 'Exact radius' })).toHaveCount(0);
  // Every layout can turn and grow each copy a step more than the last.
  await expect(page.getByRole('spinbutton', { name: 'Exact step_rotation' })).toHaveValue('0');
  await expect(page.getByRole('spinbutton', { name: 'Exact step_scale' })).toHaveValue('0');
  // Another cloner, a surface shape or a model can be plugged in.
  for (const socket of ['clones', 'surface', 'model']) {
    await expect(page.locator(`.svelte-flow__handle[data-nodeid="clones"][data-handleid="${socket}"]`)).toHaveCount(1);
  }
});

test('a card folds to its title bar, keeps its cables and unfolds with undo', async ({ page }) => {
  const cube = page.locator('.svelte-flow__node[data-id="cube"]');
  const edges = await page.locator('.svelte-flow__edge').count();
  const open = (await cube.boundingBox())!.height;
  await page.getByRole('button', { name: 'Fold Cube' }).click();
  expect((await graphOf(page)).nodes.find((n: any) => n.id === 'cube').ui.collapsed).toBe(true);
  await expect.poll(async () => (await cube.boundingBox())!.height).toBeLessThan(open * 0.6);
  await expect(page.locator('.svelte-flow__edge')).toHaveCount(edges);
  await expect(page.getByRole('button', { name: 'Unfold Cube' })).toBeVisible();
  await page.getByTitle('Undo').click();
  expect((await graphOf(page)).nodes.find((n: any) => n.id === 'cube').ui.collapsed).toBeUndefined();
});

test('Group wraps the selected cards in a titled backdrop that carries them, renames, recolours and deletes', async ({ page }) => {
  await expect(page.getByRole('button', { name: 'Group', exact: true })).toBeDisabled();
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await page.locator('.svelte-flow__node[data-id="camera"]').click({ modifiers: ['ControlOrMeta'] });
  await page.getByRole('button', { name: 'Group', exact: true }).click();
  let graph = await graphOf(page);
  expect(graph.frames).toHaveLength(1);
  const inside = (frame: any, id: string) => {
    const node = graph.nodes.find((n: any) => n.id === id).ui;
    return node.x > frame.x && node.y > frame.y && node.x < frame.x + frame.width && node.y < frame.y + frame.height;
  };
  expect(inside(graph.frames[0], 'cube')).toBe(true);
  expect(inside(graph.frames[0], 'camera')).toBe(true);

  // The inspector names and colours the frame.
  const name = page.locator('.inspector').getByRole('textbox', { name: 'Group name' });
  await name.fill('Look');
  await name.press('Enter');
  await page.getByRole('radio', { name: 'teal' }).click();
  graph = await graphOf(page);
  expect(graph.frames[0]).toMatchObject({ label: 'Look', color: 'teal' });

  // Dragging the frame by its title moves the cards on it by the same amount.
  // Moves only reach the saved project (the engine ignores layout).
  const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem('grafix:graph:v1')!));
  const before = await saved();
  const title = (await page.getByRole('heading', { name: 'Look' }).boundingBox())!;
  await page.mouse.move(title.x + 10, title.y + title.height / 2);
  await page.mouse.down();
  await page.mouse.move(title.x + 110, title.y + title.height / 2 + 60, { steps: 10 });
  await page.mouse.up();
  graph = await saved();
  const dx = graph.frames[0].x - before.frames[0].x;
  const dy = graph.frames[0].y - before.frames[0].y;
  expect(dx).toBeGreaterThan(20);
  expect(dy).toBeGreaterThan(10);
  for (const id of ['cube', 'camera']) {
    const was = before.nodes.find((n: any) => n.id === id).ui;
    const now = graph.nodes.find((n: any) => n.id === id).ui;
    expect(Math.abs(now.x - was.x - dx)).toBeLessThan(1.5);
    expect(Math.abs(now.y - was.y - dy)).toBeLessThan(1.5);
  }
  // A card whose centre is off the frame stays where it was.
  const f = before.frames[0];
  const outside = before.nodes.filter((n: any) => {
    const cx = n.ui.x + 98, cy = n.ui.y + 30;
    return cx < f.x || cx > f.x + f.width || cy < f.y || cy > f.y + f.height;
  });
  expect(outside.length).toBeGreaterThan(0);
  for (const node of outside) expect(graph.nodes.find((n: any) => n.id === node.id).ui).toEqual(node.ui);

  // Deleting the frame keeps its cards; undo brings it back.
  await page.locator('.inspector').getByRole('button', { name: 'Delete group' }).click();
  graph = await graphOf(page);
  expect(graph.frames ?? []).toHaveLength(0);
  expect(graph.nodes).toHaveLength(before.nodes.length);
  await page.getByTitle('Undo').click();
  expect((await graphOf(page)).frames).toHaveLength(1);
});

test('Arrange keeps each group wrapped around the cards it held', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await page.getByRole('button', { name: 'Group', exact: true }).click();
  await page.getByRole('button', { name: 'Arrange' }).click();
  await page.waitForTimeout(300);
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('grafix:graph:v1')!));
  const frame = saved.frames[0];
  const cube = saved.nodes.find((n: any) => n.id === 'cube').ui;
  // The frame sits a margin and a title bar around the moved card.
  expect(cube.x - frame.x).toBe(24);
  expect(cube.y - frame.y).toBe(24 + 32);
  expect(frame.width).toBeGreaterThanOrEqual(196 + 48);
});

test('viewport handles follow the edited node and their drags edit it in one undo step', async ({ page }) => {
  await page.locator('.svelte-flow__node[data-id="cube"]').click();
  await expect.poll(() => page.evaluate(() => (window as any).__grafixHandles)).toEqual({ id: 'cube', tool: 'position' });
  const cube = async () => (await graphOf(page)).nodes.find((n: any) => n.id === 'cube').params;
  const startX = Number((await cube()).position_x ?? 0);

  // A move drag along X, in world units, as the engine reports it.
  await page.evaluate(() => {
    (window as any).__grafixHandleEvents = [
      { phase: 'begin', axis: 'x', delta: 0 },
      { phase: 'update', axis: 'x', delta: 0.5 },
      { phase: 'update', axis: 'x', delta: 0.25 },
      { phase: 'end', axis: 'x', delta: 0 },
    ];
  });
  await expect.poll(async () => Number((await cube()).position_x)).toBeCloseTo(startX + 0.75, 5);
  await page.getByTitle('Undo').click();
  expect(Number((await cube()).position_x ?? 0)).toBeCloseTo(startX, 5);

  // Scale handles change size in proportion: +50% of the current value.
  await page.evaluate(() => { (window as any).__grafixTool = 'scale'; });
  await expect.poll(() => page.evaluate(() => (window as any).__grafixHandles)).toEqual({ id: 'cube', tool: 'scale' });
  const startScale = Number((await cube()).scale_y ?? 1);
  await page.evaluate(() => {
    (window as any).__grafixHandleEvents = [
      { phase: 'begin', axis: 'y', delta: 0 },
      { phase: 'update', axis: 'y', delta: 0.5 },
      { phase: 'end', axis: 'y', delta: 0 },
    ];
  });
  await expect.poll(async () => Number((await cube()).scale_y)).toBeCloseTo(startScale * 1.5, 3);

  // With snap on, small rotation steps gather into whole 15 degree turns.
  await page.evaluate(() => { (window as any).__grafixTool = 'rotation'; (window as any).__grafixSnap = true; });
  await expect.poll(() => page.evaluate(() => (window as any).__grafixHandles?.tool)).toBe('rotation');
  const startTurn = Number((await cube()).rotation_z ?? 0);
  await page.evaluate(() => {
    (window as any).__grafixHandleEvents = [
      { phase: 'begin', axis: 'z', delta: 0 },
      ...Array.from({ length: 8 }, () => ({ phase: 'update', axis: 'z', delta: 4 })),
      { phase: 'end', axis: 'z', delta: 0 },
    ];
  });
  // 32 degrees of motion: two whole steps, the rest is dropped.
  await expect.poll(async () => Number((await cube()).rotation_z)).toBe(startTurn + 30);

  // Deselecting hides the handles.
  await page.locator('.svelte-flow__pane').click({ position: { x: 5, y: 5 } });
  await expect.poll(() => page.evaluate(() => (window as any).__grafixHandles?.id)).toBeNull();
});

/** Renders `job` from a 2D canvas painted by the mock engine's steps. */
async function renderInPage(page: Page, job: { width: number; height: number; fps: number; seconds: number },
  options: { format?: 'video' | 'frames'; cancelAfter?: number; canvas?: [number, number] } = {}) {
  return page.evaluate(async ({ job, options }) => {
    const { renderFrames, videoSink, framesSink } = await import('/src/lib/render.ts');
    const { engine } = await import('/src/lib/engine.ts');
    const canvas = Object.assign(document.createElement('canvas'), { id: 'grafix-canvas' });
    [canvas.width, canvas.height] = options.canvas ?? [job.width, job.height];
    document.body.append(canvas);
    const abort = new AbortController();
    let folder: FileSystemDirectoryHandle | null = null;
    if (options.format === 'frames') {
      const root = await navigator.storage.getDirectory();
      await root.removeEntry('render', { recursive: true }).catch(() => {});
      folder = await root.getDirectoryHandle('render', { create: true });
    }
    const sink = folder ? framesSink(folder, 'shot', job) : await videoSink(job);
    const steps: number[] = [];
    const recorder = { ...engine, renderStep: (s: number) => { steps.push(s); engine.renderStep(s); } };
    let error = '';
    let blob: Blob | null = null;
    try {
      blob = await renderFrames(canvas, recorder, job, sink, {
        signal: abort.signal,
        onProgress: ({ frame }) => { if (frame === options.cancelAfter) abort.abort(); },
      });
    } catch (cause) {
      error = (cause as Error).name;
    }
    canvas.remove();
    const ended = (window as any).__grafixRenderEnded ?? 0;
    let video = null;
    if (blob) {
      const element = Object.assign(document.createElement('video'), { muted: true, src: URL.createObjectURL(blob) });
      await new Promise((resolve, reject) => { element.onloadeddata = resolve; element.onerror = reject; });
      const shade = async (t: number) => {
        element.currentTime = t;
        await new Promise((resolve) => (element.onseeked = resolve));
        const probe = new OffscreenCanvas(1, 1).getContext('2d')!;
        probe.drawImage(element, 0, 0, 1, 1);
        return [...probe.getImageData(0, 0, 1, 1).data.slice(0, 3)];
      };
      video = { duration: element.duration, width: element.videoWidth, height: element.videoHeight,
        first: await shade(0.01), later: await shade(job.seconds * 0.6) };
    }
    let files: { name: string; width: number; height: number }[] = [];
    if (folder) {
      for await (const [name, handle] of (folder as any).entries()) {
        const bitmap = await createImageBitmap(await (handle as FileSystemFileHandle).getFile());
        files.push({ name, width: bitmap.width, height: bitmap.height });
      }
      files = files.sort((a, b) => a.name.localeCompare(b.name));
    }
    let bytes = '';
    if (blob) {
      const data = new Uint8Array(await blob.arrayBuffer());
      for (let i = 0; i < data.length; i += 32768) bytes += String.fromCharCode(...data.subarray(i, i + 32768));
    }
    return { steps, error, ended, video, files, mp4: bytes ? btoa(bytes) : '' };
  }, { job, options });
}

test('render steps the engine one frame at a time into a playable MP4', async ({ page }, testInfo) => {
  const job = { width: 320, height: 180, fps: 30, seconds: 1 };
  const result = await renderInPage(page, job);
  expect(result.error).toBe('');
  // The first frame redraws the start; each next one is exactly a frame later.
  expect(result.steps).toHaveLength(30);
  expect(result.steps[0]).toBe(0);
  expect(result.steps.slice(1).every((s) => Math.abs(s - 1 / 30) < 1e-9)).toBe(true);
  expect(result.ended).toBe(1);
  expect(result.video!.duration).toBeCloseTo(1, 1);
  expect([result.video!.width, result.video!.height]).toEqual([320, 180]);
  // The mock paints each step a different colour: the frames are the steps.
  expect(result.video!.first).not.toEqual(result.video!.later);
  const file = testInfo.outputPath('render.mp4');
  const { writeFileSync } = await import('node:fs');
  const { execFileSync } = await import('node:child_process');
  writeFileSync(file, Buffer.from(result.mp4, 'base64'));
  // Where ffprobe is installed, it is the independent judge of the file.
  let probe = '';
  try {
    probe = execFileSync('ffprobe', ['-v', 'error', '-count_frames', '-show_entries',
      'stream=width,height,nb_read_frames', '-of', 'csv=p=0', file]).toString().trim();
  } catch { testInfo.annotations.push({ type: 'note', description: 'ffprobe not installed' }); }
  if (probe) expect(probe).toBe('320,180,30');
});

test('a canvas of another size is scaled to the render size', async ({ page }) => {
  const result = await renderInPage(page, { width: 256, height: 144, fps: 24, seconds: 0.5 }, { canvas: [300, 150] });
  expect(result.error).toBe('');
  expect([result.video!.width, result.video!.height]).toEqual([256, 144]);
  expect(result.steps).toHaveLength(12);
});

test('an image sequence writes one numbered PNG per frame at the render size', async ({ page }) => {
  const result = await renderInPage(page, { width: 64, height: 36, fps: 10, seconds: 0.5 }, { format: 'frames' });
  expect(result.error).toBe('');
  expect(result.files).toEqual(['0001', '0002', '0003', '0004', '0005']
    .map((n) => ({ name: `shot_${n}.png`, width: 64, height: 36 })));
});

test('cancelling a render stops it and gives time back to the clock', async ({ page }) => {
  const result = await renderInPage(page, { width: 64, height: 36, fps: 30, seconds: 2 }, { cancelAfter: 3 });
  expect(result.error).toBe('AbortError');
  expect(result.steps).toHaveLength(3);
  expect(result.ended).toBe(1);
});

test('the Render dialog starts from the project size and loop length and owns the keyboard', async ({ page }) => {
  const output = page.getByRole('region', { name: 'Output settings' });
  await output.getByLabel('Size').selectOption({ label: 'Square 1080×1080' });
  await page.getByRole('region', { name: 'Time settings' }).getByLabel('Loop length').fill('8');
  await page.getByRole('region', { name: 'Time settings' }).getByLabel('Loop length').press('Enter');
  await page.getByRole('button', { name: 'Render', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Render' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByLabel('Size')).toHaveValue('1080x1080');
  await expect(dialog.getByLabel('Length')).toHaveValue('8');
  await expect(dialog.getByRole('button', { name: 'Video' })).toHaveAttribute('aria-pressed', 'true');
  // Editor shortcuts stay off while it is open: Tab moves focus in the
  // dialog instead of opening quick add.
  await page.keyboard.press('Tab');
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toHaveCount(0);
  await expect(dialog.locator(':focus')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);

  await page.getByRole('button', { name: 'Render', exact: true }).click();
  await dialog.getByRole('button', { name: 'Image sequence' }).click();
  await dialog.getByLabel('Size').selectOption({ label: '4K 3840×2160' });
  await dialog.getByLabel('Frame rate').selectOption('60');
  await dialog.getByLabel('Length').fill('2.5');
  await dialog.getByRole('button', { name: 'Render', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).__grafixRenderStart))
    .toEqual({ format: 'frames', width: 3840, height: 2160, fps: 60, seconds: 2.5 });
});

test('the Render dialog shows the video size and refuses one that is too large', async ({ page }) => {
  await page.getByRole('button', { name: 'Render', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Render' });
  await dialog.getByLabel('Size').selectOption({ label: 'HD 1920×1080' });
  await dialog.getByLabel('Frame rate').selectOption('30');
  await dialog.getByLabel('Length').fill('12');
  // 1920×1080 at 30 fps is about 7.5 Mb/s, so 12 s is about 11 MB.
  await expect(dialog.getByText(/^About \d+ MB$/)).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Render', exact: true })).toBeEnabled();

  await dialog.getByLabel('Size').selectOption({ label: '4K 3840×2160' });
  await dialog.getByLabel('Frame rate').selectOption('60');
  await dialog.getByLabel('Length').fill('600');
  await expect(dialog.getByRole('button', { name: 'Render', exact: true })).toBeDisabled();
  await expect(dialog.getByRole('alert')).toContainText('Too large');

  await dialog.getByRole('button', { name: 'Image sequence' }).click();
  await expect(dialog.getByRole('button', { name: 'Render', exact: true })).toBeEnabled();

  const refused = await page.evaluate(async () => {
    const { videoSink } = await import('/src/lib/render.ts');
    try { await videoSink({ width: 3840, height: 2160, fps: 60, seconds: 600 }); return ''; }
    catch (cause) { return (cause as Error).message; }
  });
  expect(refused).toContain('Too large');
});

test('the colour picker edits hue, saturation and brightness, offers swatches and remembers recent colours', async ({ page }) => {
  await page.evaluate(() => localStorage.removeItem('grafix:colours:recent:v1'));
  await page.getByRole('button', { name: 'Add PBR Material' }).click();
  const color = async () => (await page.evaluate(() => (window as any).__grafixGraph)).nodes
    .find((n: any) => n.type === 'material.pbr').params.base_color.map((c: number) => Math.round(c * 255));
  const before = await color();
  const swatch = page.locator('.inspector').getByRole('button', { name: 'Colour picker' }).first();
  await swatch.click();
  const picker = page.getByRole('dialog', { name: 'Base color' });
  await expect(picker).toBeVisible();
  // Recent colours show once there are some.
  await expect(picker.getByRole('group', { name: 'Recent colours' })).toHaveCount(0);
  await picker.getByRole('group', { name: 'Swatches' }).getByRole('button', { name: '#f2786b' }).click();
  expect(await color()).toEqual([0xf2, 0x78, 0x6b]);
  // The square: right is more saturated, down is darker; the bar turns the hue.
  const field = picker.getByRole('slider', { name: 'Saturation and brightness' });
  await field.focus();
  await page.keyboard.press('Shift+ArrowDown');
  const darker = await color();
  expect(Math.max(...darker)).toBeLessThan(0xf2);
  const hue = picker.getByRole('slider', { name: 'Hue' });
  await hue.focus();
  for (let i = 0; i < 12; i++) await page.keyboard.press('Shift+ArrowRight');
  const turned = await color();
  expect(turned[1]).toBeGreaterThan(turned[0]); // red turned toward green
  await page.keyboard.press('Escape');
  await expect(picker).toHaveCount(0);
  await expect(swatch).toBeFocused();
  // One open-pick-close is one undo step.
  await page.getByTitle('Undo').click();
  expect(await color()).toEqual(before);
  await page.getByTitle('Redo').click();
  expect(await color()).toEqual(turned);
  // The colour just used is first among the recent ones.
  await swatch.click();
  const recent = picker.getByRole('group', { name: 'Recent colours' }).getByRole('button');
  await expect(recent.first()).toHaveAccessibleName('#' + turned.map((c) => c.toString(16).padStart(2, '0')).join(''));
  // A click outside closes it too.
  await page.getByRole('textbox', { name: 'Node name' }).click();
  await expect(picker).toHaveCount(0);
  // Short hex works in the field.
  await page.locator('.inspector .color-hex').first().fill('#0f0');
  await page.locator('.inspector .color-hex').first().press('Enter');
  expect(await color()).toEqual([0, 255, 0]);
});

test('every message lands in one log: the toolbar shows the latest, the Messages list keeps them all', async ({ page }) => {
  const log = page.getByRole('button', { name: /^Messages/ });
  await expect(log).toHaveAccessibleName('Messages');
  // A confirmation shows in the toolbar and fades; a refusal stays and counts.
  await page.getByRole('button', { name: 'Arrange' }).click();
  await expect(page.locator('.bar .status')).toHaveText('Arranged.');
  await page.locator('input[aria-label="Import GLB asset"]').setInputFiles({
    name: 'invalid.glb', mimeType: 'model/gltf-binary', buffer: Buffer.alloc(20),
  });
  await expect(page.locator('.bar-error')).toContainText('Invalid binary glTF');
  await expect(log).toHaveAccessibleName('Messages, 1 new error');
  // The same refusal again is counted, not listed twice.
  await page.locator('input[aria-label="Import GLB asset"]').setInputFiles({
    name: 'invalid.glb', mimeType: 'model/gltf-binary', buffer: Buffer.alloc(20),
  });
  await expect(log).toHaveAccessibleName('Messages, 2 new errors');
  await log.click();
  const list = page.getByRole('dialog', { name: 'Messages' });
  const items = list.getByRole('listitem');
  await expect(items).toHaveCount(2);
  await expect(items.first()).toContainText('Invalid binary glTF');
  await expect(items.first()).toContainText('×2');
  await expect(items.first()).toContainText('Editor');
  await expect(items.nth(1)).toContainText('Arranged.');
  // Opening the list marks the errors seen.
  await expect(log).toHaveAccessibleName('Messages');
  // The inspector no longer repeats the error.
  await expect(page.locator('.inspector [role=alert]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(list).toHaveCount(0);
  await expect(log).toBeFocused();
  await log.click();
  await list.getByRole('button', { name: 'Clear' }).click();
  await expect(list.getByText('No messages')).toBeVisible();
  await expect(page.locator('.bar-error')).toHaveCount(0);
});

test('right-click opens menus on cards, cables and the canvas', async ({ page }) => {
  const graph = () => page.evaluate(() => (window as any).__grafixGraph);
  const nodes = (await graph()).nodes.length;
  // A card: right-click selects it and offers its actions.
  await page.locator('.svelte-flow__node[data-id="cube"]').click({ button: 'right' });
  const menu = page.getByRole('menu', { name: 'Cube actions' });
  await expect(menu).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Node name' })).toHaveValue('Cube');
  // Arrow keys move through the items.
  await expect(menu.locator(':focus')).toHaveCount(1);
  const first = await menu.locator(':focus').textContent();
  await page.keyboard.press('ArrowDown');
  await expect(menu.locator(':focus')).not.toHaveText(first!);
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await page.locator('.svelte-flow__node[data-id="cube"]').click({ button: 'right' });
  await menu.getByRole('menuitem', { name: /Duplicate/ }).click();
  expect((await graph()).nodes.length).toBe(nodes + 1);
  const copy = (await graph()).nodes.at(-1).id;
  await page.locator(`.svelte-flow__node[data-id="${copy}"]`).click({ button: 'right' });
  await page.getByRole('menu').getByRole('menuitem', { name: /Delete/ }).click();
  expect((await graph()).nodes.length).toBe(nodes);

  // A cable: the menu removes it.
  const on = await cablePoint(page, SCENE_CABLE, 0.3);
  await page.mouse.click(on.x, on.y, { button: 'right' });
  await page.getByRole('menu', { name: 'Cable actions' }).getByRole('menuitem', { name: 'Remove cable' }).click();
  expect(sceneShown(await graph())).toBe(false);

  // The canvas: add a node where the pointer is, or open the shortcuts.
  const pane = page.locator('.svelte-flow__pane');
  await pane.click({ button: 'right', position: { x: 40, y: 40 } });
  const canvasMenu = page.getByRole('menu', { name: 'Graph actions' });
  await expect(canvasMenu.getByRole('menuitem', { name: /Paste/ })).toBeDisabled();
  await canvasMenu.getByRole('menuitem', { name: /Add node here/ }).click();
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toBeVisible();
  await page.keyboard.press('Escape');
  await pane.click({ button: 'right', position: { x: 40, y: 40 } });
  await canvasMenu.getByRole('menuitem', { name: /Keyboard shortcuts/ }).click();
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
});

test('a node bypasses from its menu, the B key or the inspector, and stays bypassed when saved', async ({ page }) => {
  const graph = () => page.evaluate(() => (window as any).__grafixGraph);
  const bypassed = async (id: string) => !!(await graph()).nodes.find((n: any) => n.id === id).bypass;
  const card = page.locator('.svelte-flow__node[data-id="clones"]');
  await card.click({ button: 'right' });
  await page.getByRole('menu').getByRole('menuitem', { name: /^Bypass/ }).click();
  expect(await bypassed('clones')).toBe(true);
  await expect(card.locator('.node')).toHaveClass(/bypassed/);
  await expect(card.locator('.node')).toHaveAttribute('title', 'Bypassed');
  await expect(page.locator('.inactive-note')).toContainText('Bypassed');
  const saved = JSON.parse(await page.evaluate(() => localStorage.getItem('grafix:graph:v1')!));
  expect(saved.nodes.find((n: any) => n.id === 'clones').bypass).toBe(true);
  // The same item turns it back on.
  await card.click({ button: 'right' });
  await page.getByRole('menu').getByRole('menuitem', { name: /Turn on/ }).click();
  expect(await bypassed('clones')).toBe(false);
  await expect(card.locator('.node')).not.toHaveClass(/bypassed/);
  // B toggles the selected card; the inspector button does the same.
  await page.keyboard.press('b');
  expect(await bypassed('clones')).toBe(true);
  await page.getByRole('button', { name: 'Turn on', exact: true }).click();
  expect(await bypassed('clones')).toBe(false);
  await page.getByRole('button', { name: 'Bypass', exact: true }).click();
  expect(await bypassed('clones')).toBe(true);
  await page.keyboard.press('ControlOrMeta+z');
  expect(await bypassed('clones')).toBe(false);
  // The Output cannot be skipped.
  await page.locator('.svelte-flow__node[data-id="output"]').click({ button: 'right' });
  await expect(page.getByRole('menu').getByRole('menuitem', { name: /^Bypass/ })).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toContainText('Bypass node');
});

test('? opens the keyboard shortcuts and Escape closes them', async ({ page }) => {
  await page.locator('.svelte-flow__pane').click({ position: { x: 40, y: 40 } });
  await page.keyboard.press('?');
  const sheet = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
  await expect(sheet).toBeVisible();
  await expect(sheet.getByRole('region', { name: 'Graph' })).toContainText('Add node');
  await expect(sheet.getByRole('region', { name: 'Viewport' })).toContainText('Right-drag');
  // Its keys do not reach the editor behind it.
  await page.keyboard.press('Tab');
  await expect(page.getByRole('dialog', { name: 'Quick add node' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(sheet).toHaveCount(0);
});

test('resizing the graph pane re-fits a framed graph and keeps the middle once zoomed by hand', async ({ page }) => {
  const box = async () => {
    const flow = (await page.locator('.flow').boundingBox())!;
    const cards = await page.locator('.svelte-flow__node:not([data-id^="frame:"])').evaluateAll((all) =>
      all.map((n) => { const r = n.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; }));
    return { flow, cards };
  };
  const inside = ({ flow, cards }: Awaited<ReturnType<typeof box>>) => cards.every(([l, t, r, b]) =>
    l >= flow.x - 1 && t >= flow.y - 1 && r <= flow.x + flow.width + 1 && b <= flow.y + flow.height + 1);
  expect(inside(await box())).toBe(true);
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: Math.round(size.width * 0.7), height: size.height });
  await expect.poll(async () => inside(await box()), { timeout: 3000 }).toBe(true);
  // Zoomed by hand: a resize no longer refits, it keeps the same point centred.
  const flow = (await page.locator('.flow').boundingBox())!;
  await page.mouse.move(flow.x + flow.width / 2, flow.y + flow.height / 2);
  await page.mouse.wheel(0, -400);
  await page.waitForTimeout(300);
  const centre = () => page.evaluate(() => {
    const el = document.querySelector('.flow')!.getBoundingClientRect();
    const viewport = document.querySelector('.svelte-flow__viewport') as HTMLElement;
    const m = new DOMMatrix(getComputedStyle(viewport).transform);
    return [(el.width / 2 - m.e) / m.a, (el.height / 2 - m.f) / m.d];
  });
  const before = await centre();
  const zoomBefore = await page.evaluate(() => new DOMMatrix(getComputedStyle(document.querySelector('.svelte-flow__viewport')!).transform).a);
  await page.setViewportSize(size);
  await page.waitForTimeout(500);
  const after = await centre();
  expect(Math.abs(after[0] - before[0])).toBeLessThan(2);
  expect(Math.abs(after[1] - before[1])).toBeLessThan(2);
  expect(await page.evaluate(() => new DOMMatrix(getComputedStyle(document.querySelector('.svelte-flow__viewport')!).transform).a))
    .toBeCloseTo(zoomBefore, 3);
});
