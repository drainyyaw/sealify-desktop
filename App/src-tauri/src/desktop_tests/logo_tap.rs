use super::{run_with_profile, until};

#[test]
#[ignore = "isolated WebView2 profile and muted audio output"]
fn desktop_logo_tap() {
    run_with_profile(
        false,
        |dir| std::fs::write(dir.join("listening.json"), br#"{"volume":100}"#).unwrap(),
        |window, _, _| async move {
            until(
                &window,
                "!one('.startup') && click(one('nav button:nth-child(2)'))",
            )
            .await?;
            until(&window, "one('.library')").await?;
            window.eval(r#"{
                window.logoClips=[];
                window.logoClicks=[];
                const original=HTMLMediaElement.prototype.play;
                HTMLMediaElement.prototype.play=function(){
                    if(this.src.includes('LogoClick-'))logoClicks.push(this);
                    if(this.src.includes('LogoTap-'))logoClips.push(this);
                    return original.call(this);
                };
                window.tapLogo=count=>{
                    const image=document.querySelector('header .brand img');
                    for(let i=0;i<count;i++)image.dispatchEvent(new MouseEvent('click',{bubbles:true,detail:1}));
                };
                tapLogo(1);
            }"#).map_err(|e| e.to_string())?;
            until(&window, "one('.hero') && !logoClips.length && logoClicks.length===1 && logoClicks[0].currentTime>0 && logoClicks[0].volume===.25 && Math.abs(logoClicks[0].duration-.226)<.04").await?;
            tokio::time::sleep(std::time::Duration::from_millis(2050)).await;
            window
                .eval("tapLogo(9);window.beforeTenth=logoClips.length;tapLogo(1);tapLogo(20)")
                .map_err(|e| e.to_string())?;
            until(
                &window,
                "beforeTenth===0 && logoClips.length===1 && logoClips[0].currentTime>0 && logoClicks.length===10 && new Set(logoClicks).size===1 && logoClicks[0].paused",
            )
            .await?;
            window
                .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
                .map_err(|e| e.to_string())?;
            until(&window, "logoClips[0].paused").await?;
            window
                .eval(
                    "tapLogo(10);window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))",
                )
                .map_err(|e| e.to_string())?;
            until(&window, "logoClips.length===1 && logoClicks.length===10").await?;
            for count in 2..=8 {
                window.eval("tapLogo(10)").map_err(|e| e.to_string())?;
                until(
                    &window,
                    &format!("logoClips.length==={count} && logoClips.at(-1).currentTime>0"),
                )
                .await?;
                window
                    .eval("logoClips.at(-1).playbackRate=4")
                    .map_err(|e| e.to_string())?;
                until(&window, "logoClips.at(-1).ended").await?;
            }
            until(
                &window,
                r#"(() => {
                const ids=logoClips.map(audio=>Number(audio.src.match(/LogoTap-([1-4])-/)?.[1]));
                return [0,4].every(start=>new Set(ids.slice(start,start+4)).size===4) &&
                    logoClips.every((audio,i)=>{
                        const id=ids[i];
                        const lufs=[-12.99,-13.21,-12.84,-11.79][id-1];
                        return id!==ids[i-1] && audio.duration>2 && audio.duration<2.55 &&
                            Math.abs(lufs + 20*Math.log10(audio.volume) + 16.4)<.1;
                    });
            })()"#,
            )
            .await
        },
    );
}
