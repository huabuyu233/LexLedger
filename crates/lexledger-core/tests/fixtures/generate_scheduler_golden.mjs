// Run from the project root after npm ci:
// node crates/lexledger-core/tests/fixtures/generate_scheduler_golden.mjs
import { fsrs, createEmptyCard, Rating, FSRSVersion } from 'ts-fsrs';
import { writeFileSync } from 'node:fs';

const scheduler = fsrs({ enable_fuzz: false, enable_short_term: false });
const day = 86_400_000;
const start = Date.parse('2026-12-22T23:59:00.123Z');

function scenario(name, steps, initial = null) {
  let card = initial;
  const actions = steps.map(([at, ok]) => {
    const now = new Date(at);
    card = scheduler.next(card ?? createEmptyCard(now), now, ok ? Rating.Good : Rating.Again).card;
    return { at, ok, card };
  });
  return { name, initial, actions };
}

const initialCard = (stability, difficulty, state = 2) => ({
  due: new Date(start + day).toISOString(),
  last_review: new Date(start - day).toISOString(),
  stability, difficulty, elapsed_days: 1, scheduled_days: 2,
  reps: 42, lapses: 8, learning_steps: 0, state,
});

const cases = [
  scenario('new remembered and subsequent reviews', [
    [start, true], [start + 120_000, true],
    [start + 3 * day, true], [start + 9 * day, false],
    [start + 10 * day, true], [start + 17 * day, false],
    [start + 18 * day, true], [start + 58 * day, true],
  ]),
  scenario('new forgotten and repeated recall on the same UTC date', [
    [start, false], [start + 1_000, false], [start + 20_000, true],
    [start + day, false], [start + day + 1_000, true],
    [start + 7 * day, true], [start + 365 * day, true],
  ]),
  scenario('legacy imported learning state', [
    [start, true], [start + 2 * day, false], [start + 6 * day, true],
  ], initialCard(2.665, 4.12, 1)),
  scenario('legacy imported relearning state', [
    [start, false], [start + 4 * day, true],
  ], initialCard(22.8713, 7.12, 3)),
  scenario('long gaps and intervals at the upper limit', [
    [start, true], [start + 40 * day, true],
    [start + 3650 * day, false], [start + 3651 * day, true],
  ], initialCard(36500, 1.1)),
  scenario('smallest allowed memory state', [
    [start, false], [start + day, false], [start + 2 * day, true],
  ], initialCard(0.001, 10)),
];

writeFileSync(
  new URL('./scheduler-golden.json', import.meta.url),
  JSON.stringify({ engine: FSRSVersion, parameters: scheduler.parameters, cases }, null, 2) + '\n',
);
