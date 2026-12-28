import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { connectWidget, type Widget, type WidgetEvent } from './Widget';

type Listener = (event: WidgetEvent, widget: Widget) => void;

export class OnlineFrame {
  readonly id: string;
  ready = $state(false);
  widget?: Widget;
  private duration?: number;
  private sound?: Extract<WidgetEvent, {kind:'getCurrentSound'}>;
  private listener?: Listener;
  private timer?: number;
  private retired = false;
  private readonly evict: () => void;
  private readonly availability: (allowed: boolean) => void;

  constructor(id: string, evict: () => void, availability: (allowed: boolean) => void) {
    this.id = id;
    this.evict = evict;
    this.availability = availability;
    this.timer = window.setTimeout(evict, 16_000);
  }

  mount(frame: HTMLIFrameElement) {
    this.widget = connectWidget(frame, this.id, event => {
      const widget = this.widget;
      if (!widget) return;
      if (event.kind === 'ready') {
        clearTimeout(this.timer);
        this.ready = true;
        if (!this.listener) {
          widget.volume(0);
          widget.seek(0);
          this.timer = window.setTimeout(this.evict, 300_000);
        }
      } else if (event.kind === 'getDuration') {
        this.duration = event.ms;
      } else if (event.kind === 'getCurrentSound') {
        if (event.id !== this.id) return;
        this.sound = event;
        this.availability(event.downloadable);
      }
      if (this.listener) this.listener(event, widget);
      else if (event.kind === 'error') this.evict();
      else if (event.kind === 'play') widget.pause();
    });
    return () => this.destroy();
  }

  activate(listener: Listener) {
    clearTimeout(this.timer);
    this.listener = listener;
    if (!this.ready || !this.widget) return;
    if (this.duration) listener({kind:'getDuration', ms:this.duration}, this.widget);
    if (!this.widget || this.listener!==listener) return;
    if (this.sound) listener(this.sound, this.widget);
    if (this.retired) this.widget.seek(0);
    this.retired = false;
    listener({kind:'ready'}, this.widget);
  }

  park() {
    this.listener = undefined;
    this.widget?.volume(0);
    this.widget?.pause();
    this.retired = true;
    this.timer = window.setTimeout(this.evict, 120_000);
  }

  destroy() {
    clearTimeout(this.timer);
    this.listener = undefined;
    if (this.ready) this.widget?.volume(0);
    this.widget?.destroy();
    this.widget = undefined;
  }
}

export class OnlineCache {
  readonly frames = new SvelteMap<string, OnlineFrame>();
  readonly downloads = new SvelteSet<string>();
  active = $state.raw<OnlineFrame>();
  private previous?: OnlineFrame;

  private drop(frame: OnlineFrame) {
    if (frame === this.active || this.frames.get(frame.id) !== frame) return;
    if (frame === this.previous) this.previous = undefined;
    this.frames.delete(frame.id);
    frame.destroy();
  }

  private get(id: string) {
    const existing = this.frames.get(id);
    if (existing) return existing;
    const frame: OnlineFrame = new OnlineFrame(id, () => this.drop(frame), allowed => {
      this.downloads.delete(id);
      if (!allowed) return;
      if (this.downloads.size >= 160) this.downloads.delete(this.downloads.values().next().value!);
      this.downloads.add(id);
    });
    this.frames.set(id, frame);
    return frame;
  }

  prepare(targets:string[], selected?:string) {
    const wanted=new Set(targets.filter(id=>id!==this.active?.id && id!==selected).slice(0,2));
    if (this.previous) wanted.add(this.previous.id);
    if (selected) wanted.add(selected);
    for (const frame of this.frames.values()) {
      if (frame !== this.active && !wanted.has(frame.id)) this.drop(frame);
    }
    for (const id of wanted) this.get(id);
  }

  open(id: string, listener: Listener) {
    if (!this.frames.has(id) && this.frames.size >= 4) {
      const spare = [...this.frames.values()].find(item => item !== this.previous);
      if (spare) this.drop(spare);
    }
    const frame = this.get(id);
    if (frame === this.previous) this.previous = undefined;
    this.active = frame;
    frame.activate(listener);
  }

  release(keep = false) {
    const frame = this.active;
    if (!frame) return;
    this.active = undefined;
    if (keep && frame.ready) {
      frame.park();
      this.previous = frame;
    } else this.drop(frame);
  }
}
