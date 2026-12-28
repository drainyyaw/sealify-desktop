export class MemoryCache<T> {
  private values = new Map<string, { value: T; until: number }>();
  private capacity: number;
  private lifetime: number;

  constructor(capacity: number, lifetime: number) {
    this.capacity = capacity;
    this.lifetime = lifetime;
  }

  delete(key:string){this.values.delete(key);}

  get(key: string) {
    const entry = this.values.get(key);
    if (!entry) return;
    this.values.delete(key);
    if (entry.until <= Date.now()) return;
    this.values.set(key, entry);
    return entry.value;
  }

  predict(prefix: string) {
    if (prefix.length < 3) return;
    const now = Date.now();
    let latest: T | undefined;
    for (const [key, entry] of this.values) {
      if (entry.until > now && key.startsWith(prefix)) latest = entry.value;
    }
    return latest;
  }

  set(key: string, value: T) {
    this.values.delete(key);
    if (this.values.size >= this.capacity) this.values.delete(this.values.keys().next().value!);
    this.values.set(key, { value, until: Date.now() + this.lifetime });
  }
}
