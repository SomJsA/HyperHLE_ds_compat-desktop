//! PC tutorial drawing takeover. Read the initialized TutorialAnim fields each
//! frame, so retries, repeated IDs and native completion keep their own timing.
//! Android deliberately retains the touch text and original gesture artwork.
use crate::ds_chapter_overlay::{patch,wide,word};
use crate::ds_overlay_profile::Profile;
use crate::Environment;
use std::sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}};
static READY:AtomicBool=AtomicBool::new(false);
#[derive(Default)]
pub(crate) struct State {
    checked: bool,
    profile: Option<&'static Profile>,
    suppressed: bool,
    last: Option<(u32, u32, String)>,
}
#[derive(Clone)]
pub(crate) struct Snapshot {pub title:String,pub body:String}
fn snapshot()-> &'static Mutex<Option<Snapshot>> {static SNAP:OnceLock<Mutex<Option<Snapshot>>>=OnceLock::new();SNAP.get_or_init(||Mutex::new(None))}
pub(crate) fn host_snapshot()->Option<Snapshot>{snapshot().lock().ok().and_then(|s|s.clone())}
pub(crate) fn host_ready(ready:bool){READY.store(ready,Ordering::Release);}
fn eligible(phase:u32,draw:u8,hud:u32,input:u32,chapter:u32)->bool {
    matches!(phase,1..=3)&&draw!=0&&!matches!(hud,2..=14)&&input==0&&chapter==0
}
pub(crate) fn observe(env:&mut Environment) {
    if cfg!(target_os="android") || std::env::var_os("TOUCHHLE_DS_TUTORIAL_OVERLAY").is_none(){return;}
    if !env.framework_state.opengles.ds_tutorial.checked {
        let profile = Profile::identify(env).filter(|profile| profile.tutorial.matches(env, false));
        let state = &mut env.framework_state.opengles.ds_tutorial;
        state.checked = true;
        state.profile = profile;
        echo!("[DStutorial-hook] supported={}; native input/update retained profile={:?}",
            profile.is_some(), profile.map(|p| p.name));
    }
    let Some(profile) = env.framework_state.opengles.ds_tutorial.profile else { return; };
    let hud = profile.hud(env);
    let world=word(env,hud.saturating_add(4)).unwrap_or(0);
    let object=hud.saturating_add(0x2e8);
    let phase=word(env,object.saturating_add(0x8c)).unwrap_or(0);
    let draw=env.mem.get_bytes_fallible(crate::mem::ConstVoidPtr::from_bits(object.saturating_add(0xec)),1).and_then(|v|v.first()).copied().unwrap_or(0);
    // InitTutorial stores its title/text IDs in +d0/+bc. Accept either order
    // only after semantic validation against the shipped translation table.
    let a=wide(env,object.saturating_add(0xd0));let b=wide(env,object.saturating_add(0xbc));
    let mut title=None;let mut body=None;
    for id in [a,b].into_iter().flatten() {
        if id.starts_with("TUTORIAL_") && crate::ds_subtitle_overlay::text_entry(&id).is_some() {
            if id.ends_with("_TITLE"){title=Some(id);}else{body=Some(id);}
        }
    }
    let desired=hud>=0x1000&&world>=0x1000&&title.is_some()&&body.is_some()&&READY.load(Ordering::Acquire)
        &&eligible(phase,draw,word(env,hud.saturating_add(0x234)).unwrap_or(u32::MAX),word(env,hud.saturating_add(0x240)).unwrap_or(u32::MAX),word(env,hud.saturating_add(0xdb4)).unwrap_or(1));
    let current=env.framework_state.opengles.ds_tutorial.suppressed;
    let valid = profile.tutorial.matches(env, current);
    if valid && current != desired {
        patch(env, profile.tutorial.address, profile.tutorial.instruction(desired));
        env.framework_state.opengles.ds_tutorial.suppressed = desired;
    }
    let value=if desired&&valid{Some(Snapshot{title:title.unwrap(),body:body.unwrap()})}else{None};
    let key=value.as_ref().map(|s|(world,phase,s.body.clone()));
    if env.framework_state.opengles.ds_tutorial.last!=key {
        echo!("[DStutorial-view] {:?}",key);env.framework_state.opengles.ds_tutorial.last=key;
    }
    if let Ok(mut snap)=snapshot().lock(){*snap=value;}
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn hidden_paused_finished_or_chapter_owned_tutorials_restore_native(){
        for p in 1..=3 {assert!(eligible(p,1,0,0,0));assert!(!eligible(p,0,0,0,0));assert!(!eligible(p,1,2,0,0));assert!(!eligible(p,1,0,1,0));assert!(!eligible(p,1,0,0,2));}
        assert!(!eligible(0,1,0,0,0));assert!(!eligible(4,1,0,0,0));
    }
}
