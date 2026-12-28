<script lang="ts">
  import Headphones from '@lucide/svelte/icons/headphones';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import type {Preferences} from './Preferences.svelte';
  import type {Session} from './Session.svelte';
  import {rotationWeight} from './Rotation';

  let {player,preferences}:{player:Session;preferences:Preferences}=$props();
  const counts=$derived(player.counts);
  const mode=$derived(preferences.shuffle.rotation);
  const options=[['off','Выкл.'],['gentle','Мягкая'],['normal','Обычная'],['strong','Сильная']] as const;
  const number=new Intl.NumberFormat('ru-RU');
  let confirm=$state(false);
  const reduced=$derived(counts.reduced(mode,counts.now));
  const example=$derived(Math.round(100*rotationWeight({count:5,recent:[0,0,0,0,0]},mode,0)));
  async function reset(){
    await counts.resetRotation();
    if(!counts.error)player.applyShuffle(true);
    confirm=false;
  }
</script>

<section class="rotation" aria-label="Умная ротация">
  <div class="top">
    <h3><Headphones />Умная ротация</h3>
    <div class="choices" role="group" aria-label="Сила ротации">
      {#each options as [value,label]}
        <button aria-pressed={mode===value} disabled={!preferences.ready||counts.resetting} onclick={()=>preferences.setShuffle({rotation:value})}>{label}</button>
      {/each}
    </div>
  </div>
  <p>{#if mode==='off'}Все треки участвуют в каждом круге перемешивания. Счётчики продолжают работать.
    {:else}После пяти прослушиваний подряд трек попадёт примерно в {example}% новых кругов, если есть другие, редко звучавшие треки. Влияние повторов уменьшается вдвое за сутки.{/if}</p>
  <div class="stats">
    <div><strong>{number.format(counts.total)}</strong>Прослушиваний</div>
    <div><strong>{number.format(counts.size)}</strong>Разных треков</div>
    <div><strong>{number.format(reduced)}</strong>Реже в ротации</div>
  </div>
  <p>Засчитываем 30 секунд или половину трека, если он короче минуты. Ручной выбор и «Слушать следующим» всегда в приоритете.</p>
  {#if counts.error}<p role="alert">{counts.error}</p>{/if}
  {#if confirm}
    <div class="reset"><span>Вернуть всем трекам одинаковый вес? Счётчики сохранятся.</span>
      <button class="minor" disabled={counts.resetting} onclick={()=>confirm=false}>Отмена</button>
      <button class="minor" disabled={counts.resetting} onclick={reset}>Подтвердить сброс</button>
    </div>
  {:else}
    <button class="minor" disabled={!counts.ready||!counts.size} onclick={()=>confirm=true}><RotateCcw />Сбросить ротацию</button>
  {/if}
</section>

<style>
  .rotation{padding:1.05rem 1.2rem;border:1px solid var(--rule);background:var(--tint);border-radius:var(--round);margin:.35rem 0 .8rem}
  .top,h3,.choices,.reset{display:flex;align-items:center;gap:.55rem}.top,.reset{flex-wrap:wrap;justify-content:space-between}
  h3{font-size:1.13rem;letter-spacing:-.03em;margin:0}h3 :global(svg){width:1.23rem;color:var(--accent-ink)}
  .choices{border-radius:2rem;padding:.23rem;gap:.12rem;background:var(--tint)}
  .choices button{padding:.45rem .72rem;border-radius:2rem;line-height:1.25;font-size:.87rem;color:var(--muted);font-weight:680}
  .choices button:hover{color:inherit}.choices [aria-pressed=true]{color:var(--accent-ink);background:var(--accent-soft);box-shadow:inset 0 0 0 1px var(--accent-soft)}
  .stats{display:grid;grid-template-columns:repeat(3,1fr);gap:.65rem;margin:1rem 0}
  .stats div{color:var(--muted);font-size:.86rem;line-height:1.5;border-left:1px solid var(--rule);padding-left:1rem}
  .stats div:first-child{border:0;padding-left:0}.stats strong{display:block;color:var(--ink);font-size:1.5rem;letter-spacing:-.04em;font-variant-numeric:tabular-nums}
  p,.reset{margin:.65rem 0;color:var(--muted);font-size:.87rem;line-height:1.55}.reset span{margin-right:auto}
  .minor,p[role=alert]{color:var(--accent-ink)}.minor{min-height:2rem}
  @media(max-width:810px){.rotation{padding:.8rem}.choices button{padding-inline:.55rem}.stats div{padding-left:.6rem}}
</style>
