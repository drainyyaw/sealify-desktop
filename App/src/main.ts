import { mount } from 'svelte';
import { getCurrentWindow } from '@tauri-apps/api/window';
import App from './App.svelte';
import NoticeWindow from './NoticeWindow.svelte';
import './Player.css';
import './Dark.css';
import './Flow.css';
import './Glass.css';

const target=document.getElementById('app')!;
if (getCurrentWindow().label==='track-notice') {
  target.id='notice-window';
  mount(NoticeWindow,{target});
} else mount(App,{target});
