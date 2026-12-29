export const tiers = [
  { weight: 60, kinds: ['jump', 'bounce', 'stamp', 'ice'] },
  { weight: 24, kinds: ['wave', 'dash', 'photo', 'drag'] },
  { weight: 12, kinds: ['vinyl', 'pixels', 'portal', 'glitch', 'beat'] },
  { weight: 4, kinds: ['coin', 'cat', 'encore', 'dive'] },
] as const;

export type Kind = typeof tiers[number]['kinds'][number];

export const clips = {
  '683031': { label: 'Удар печати', lead: 200, length: 709, gain: .31 },
  '317656': { label: 'Пузырьки', lead: 180, length: 1000, gain: 11 },
  '473583': { label: 'Свист воздуха', lead: 146, length: 429, gain: 1.1 },
  '610672': { label: 'Скретч', lead: 100, length: 860, gain: .52 },
  '814893': { label: 'Кошка Перл', lead: 180, length: 586, gain: .48 },
  'meow-3': { label: 'meow-3.mp3', lead: 110, length: 211, gain: .85 },
  'm-e-o-w': { label: 'm-e-o-w.mp3', lead: 170, length: 1881, gain: .78 },
  'tewetwtwetew': { label: 'tewetwtwetew.mp3', lead: 80, length: 2090, gain: 3.5 },
  'щииит': { label: 'щииит.mp3', lead: 20, length: 2090, gain: 1.85 },
};
export type Clip = keyof typeof clips;
export const paired: Partial<Record<Kind, Clip>> = {
  stamp: '683031', wave: '317656', dash: '473583', vinyl: '610672', cat: '814893',
};
export const personal: readonly Clip[] = ['meow-3', 'm-e-o-w', 'tewetwtwetew', 'щииит'];
export const personalChance = .02;

export function startupGain(clip: Clip) {
  return clips[clip].gain * .04;
}

export function pickVariant(roll = Math.random(), pick = Math.random()): Kind {
  let cumulative = 0;
  for (const { weight, kinds } of tiers) {
    cumulative += weight;
    if (roll * 100 < cumulative) return kinds[Math.floor(pick * kinds.length)];
  }
  return 'jump';
}

// One independent draw per launch, including otherwise silent transitions.
export function pickSound(kind: Kind, roll = Math.random()): Clip | undefined {
  if (roll >= personalChance) return paired[kind];
  return personal[Math.floor(roll / personalChance * personal.length)];
}

export function soundCue(clip: Clip, timing: { launch: number; land: number; accent: number }) {
  const beat = clip === 'meow-3' ? timing.land : personal.includes(clip) ? timing.launch : timing.accent;
  return Math.max(800, beat - clips[clip].lead);
}
