export const defaultShortcuts = {
  wrong: 'Q',
  previous: 'W',
  right: 'E',
  star: 'S',
  note: 'N',
} as const

export type Action = keyof typeof defaultShortcuts
export type Shortcuts = Record<Action, string>
export const actions = Object.keys(defaultShortcuts) as Action[]

export function readShortcuts(value: unknown): Shortcuts {
  const keys = { ...defaultShortcuts } as Shortcuts
  if (!value || typeof value !== 'object') return keys
  for (const action of actions) {
    const key = (value as Partial<Shortcuts>)[action]
    if (typeof key !== 'string' || !/^[A-Z0-9]$/.test(key)) return { ...defaultShortcuts }
    keys[action] = key
  }
  return new Set(Object.values(keys)).size === actions.length ? keys : { ...defaultShortcuts }
}
