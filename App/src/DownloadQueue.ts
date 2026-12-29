export type SavePriority = 'playing' | 'manual' | 'next' | 'batch';
const ranks: Record<SavePriority, number> = {playing: 0, manual: 1, next: 2, batch: 3};

export type SaveJob = {
  requestId: number;
  priority: SavePriority;
  controller: AbortController;
  running: boolean;
};
type Start = (job: SaveJob) => Promise<void>;
type Entry = SaveJob & {
  start: Start;
  retry?: { start: Start; saved: () => boolean };
  finish: () => void;
  fail: (error: unknown) => void;
  done: Promise<void>;
};

export class DownloadQueue {
  private jobs = new Map<string, Entry>();
  private waiting = new Set<{url:string;priority:SavePriority}>();
  private running = 0;
  private serial = 0;

  get(url: string): SaveJob | undefined { return this.jobs.get(url); }

  enqueue(url: string, priority: SavePriority, start: Start, saved: () => boolean): Promise<void> {
    const pending = this.jobs.get(url);
    if (pending) {
      if (pending.controller.signal.aborted) {
        const request={url,priority};
        this.waiting.add(request);
        const resume=()=>{
          if (this.waiting.delete(request) && !saved()) return this.enqueue(url,priority,start,saved);
        };
        return pending.done.then(resume,resume);
      }
      const manual = priority === 'manual' && pending.priority !== 'manual';
      if (manual || ranks[priority] < ranks[pending.priority] && pending.priority !== 'manual') {
        pending.priority = priority;
        if (!pending.running) pending.start = start;
      }
      if (manual && pending.running) pending.retry = {start,saved};
      return pending.done;
    }
    let finish!: () => void;
    let fail!: (error:unknown) => void;
    const done = new Promise<void>((resolve,reject) => {finish = resolve;fail = reject;});
    this.jobs.set(url, {requestId: ++this.serial, priority, controller: new AbortController(), running: false, start, finish, fail, done});
    this.pump();
    return done;
  }

  cancel(url: string) {
    for (const request of this.waiting) if (request.url===url) this.waiting.delete(request);
    const job = this.jobs.get(url);
    if (job) this.abort(url,job);
  }

  private abort(url:string,job:Entry) {
    job.controller.abort();
    if (!job.running) {
      this.jobs.delete(url);
      job.finish();
    }
  }

  cancelBatch() {
    for (const request of this.waiting) if (request.priority==='batch') this.waiting.delete(request);
    for (const [url, job] of this.jobs) if (job.priority === 'batch') this.abort(url,job);
  }

  private pump() {
    while (this.running < 2) {
      let next: [string,Entry] | undefined;
      for (const pair of this.jobs) {
        if (pair[1].running) continue;
        if (!next || ranks[pair[1].priority] < ranks[next[1].priority]) next = pair;
      }
      if (!next) return;
      const [url,job] = next;
      this.running++;
      job.running = true;
      void this.run(url,job);
    }
  }

  private async run(url:string,job:Entry) {
    try {
      await job.start(job);
      const retry = job.retry;
      if (retry && !job.controller.signal.aborted && !retry.saved()) {
        const next: Entry = {...job, requestId: ++this.serial, controller: new AbortController(),
          start: retry.start, retry: undefined};
        this.jobs.set(url,next);
        await next.start(next);
      }
      job.finish();
    }
    catch(error) { job.fail(error); }
    finally {
      this.running--;
      this.jobs.delete(url);
      this.pump();
    }
  }
}
