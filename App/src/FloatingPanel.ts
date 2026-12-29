import { autoUpdate, computePosition, flip, offset, shift, size, type Placement, type VirtualElement } from '@floating-ui/dom';

type Anchor = HTMLElement | VirtualElement;

export function floatingPanel(reference:()=>Anchor|undefined,placement:Placement='bottom-end',gap=5) {
  return (panel:HTMLElement)=>{
    let stop:(()=>void)|undefined;
    let revision=0;
    function close(){
      revision++;
      stop?.();
      stop=undefined;
    }
    function toggle(){
      close();
      if (!panel.matches(':popover-open')) return;
      const anchor=reference();
      if (!anchor) {panel.hidePopover();return;}
      const element=anchor instanceof HTMLElement ? anchor : anchor.contextElement;
      const padding=10;
      const update=()=>{
        if (!panel.isConnected || !panel.matches(':popover-open')) return;
        if (element && !element.isConnected) {panel.hidePopover();return;}
        const request=++revision;
        void computePosition(anchor,panel,{
          placement,strategy:'fixed',
          middleware:[offset(gap),flip({padding}),shift({padding,crossAxis:true}),
            size({padding,apply({availableHeight,availableWidth}){
              if (request!==revision) return;
              panel.style.setProperty('--panel-height',`${Math.max(0,Math.floor(availableHeight))}px`);
              panel.style.maxWidth=`${Math.max(0,Math.floor(availableWidth))}px`;
            }})],
        }).then(({x,y})=>{
          if (request!==revision || !panel.matches(':popover-open')) return;
          panel.style.left=`${Math.round(x)}px`;
          panel.style.top=`${Math.round(y)}px`;
        });
      };
      stop=autoUpdate(anchor,panel,update);
    }
    panel.addEventListener('toggle',toggle);
    return ()=>{close();panel.removeEventListener('toggle',toggle);};
  };
}
