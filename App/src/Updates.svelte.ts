import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

type Action='status'|'check'|'enable'|'disable'|'download'|'restart'|'release';
type Status={
  revision:number;current:string;automatic:boolean;checked:boolean;checking:boolean;
  available:string|null;progress:number|null;ready:boolean;error:string|null;
};

class Updates {
  status=$state.raw<Status>();
  error=$state('');
  busy=$state(false);
  label=$derived.by(()=>{
    const s=this.status;
    if(!s?.available)return '';
    if(s.ready)return `Можно установить Sealify ${s.available}`;
    if(s.progress!=null)return `Загрузка Sealify ${s.available} · ${s.progress}%`;
    return `Доступно обновление Sealify ${s.available}`;
  });

  private receive(next:Status){
    if(next && (!this.status || next.revision>=this.status.revision))this.status=next;
  }

  async run(action:Action){
    if(this.busy)return;
    this.busy=true;
    this.error='';
    try{this.receive(await invoke<Status>('updates',{action}));}
    catch(error){this.error=String(error);}
    finally{this.busy=false;}
  }

  listen(){
    const subscription=getCurrentWindow().listen<Status>('sealify-update',({payload})=>this.receive(payload));
    void subscription.catch(()=>{}).then(()=>this.run('status'));
    return ()=>{void subscription.then(stop=>stop()).catch(()=>{});};
  }
}

export const updates=new Updates();
