use std::collections::{HashMap,HashSet};use std::time::Duration;use crate::input_adapter::{AdapterEvent,DeviceId,InputValue};use crate::input_mapping::NormalizedInputEvent;
const MAX_SNAPSHOT_CONTROLS:usize=128;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]pub enum InputEventProcessorError{DeviceAlreadyConnected,DeviceIdAlreadyRetired,DeviceNotConnected,NonMonotonicTimestamp,BackendUnavailable,BackendAlreadyAvailable,DeviceStateNotSynchronized,DeviceStateAlreadySynchronized,InvalidDeviceStateSnapshot}
#[derive(Clone,Copy,Debug,PartialEq)]pub enum ProcessedInputEvent<'a>{DeviceConnected{device_id:DeviceId},DeviceStateSnapshot{device_id:DeviceId,timestamp:Duration,values:&'a[InputValue]},Input{device_id:DeviceId,timestamp:Duration,event:NormalizedInputEvent<'a>},DeviceDisconnected{device_id:DeviceId,reason:Option<&'a str>},BackendReset{message:&'a str},BackendRecovered}
pub struct InputEventProcessor{connected:HashSet<DeviceId>,awaiting_snapshot:HashSet<DeviceId>,highest_device_id:Option<DeviceId>,last_timestamp:HashMap<DeviceId,Duration>,backend_available:bool}
impl Default for InputEventProcessor{fn default()->Self{Self{connected:HashSet::new(),awaiting_snapshot:HashSet::new(),highest_device_id:None,last_timestamp:HashMap::new(),backend_available:true}}}
impl InputEventProcessor{pub fn process<'a>(&mut self,event:&'a AdapterEvent)->Result<Option<ProcessedInputEvent<'a>>,InputEventProcessorError>{match event{
AdapterEvent::DeviceConnected(d)=>{if !self.backend_available{return Err(InputEventProcessorError::BackendUnavailable)}if self.connected.contains(&d.id){return Err(InputEventProcessorError::DeviceAlreadyConnected)}if self.highest_device_id.is_some_and(|x|d.id.0<=x.0){return Err(InputEventProcessorError::DeviceIdAlreadyRetired)}self.highest_device_id=Some(d.id);self.connected.insert(d.id);self.awaiting_snapshot.insert(d.id);Ok(Some(ProcessedInputEvent::DeviceConnected{device_id:d.id}))}
AdapterEvent::DeviceStateSnapshot{device_id,timestamp,values}=>{if !self.backend_available{return Err(InputEventProcessorError::BackendUnavailable)}if !self.connected.contains(device_id){return Err(InputEventProcessorError::DeviceNotConnected)}if !self.awaiting_snapshot.contains(device_id){return self.reject_snapshot(*device_id,InputEventProcessorError::DeviceStateAlreadySynchronized)}if values.len()>MAX_SNAPSHOT_CONTROLS{return self.reject_snapshot(*device_id,InputEventProcessorError::InvalidDeviceStateSnapshot)}if self.last_timestamp.get(device_id).is_some_and(|x|timestamp<x){return self.reject_snapshot(*device_id,InputEventProcessorError::NonMonotonicTimestamp)}let mut seen=HashSet::new();for v in values{if !active(v)||!seen.insert(key(v)){return self.reject_snapshot(*device_id,InputEventProcessorError::InvalidDeviceStateSnapshot)}}self.last_timestamp.insert(*device_id,*timestamp);self.awaiting_snapshot.remove(device_id);Ok(Some(ProcessedInputEvent::DeviceStateSnapshot{device_id:*device_id,timestamp:*timestamp,values}))}
AdapterEvent::Input{device_id,timestamp,..}=>{if !self.backend_available{return Err(InputEventProcessorError::BackendUnavailable)}if !self.connected.contains(device_id){return Err(InputEventProcessorError::DeviceNotConnected)}if self.awaiting_snapshot.contains(device_id){return Err(InputEventProcessorError::DeviceStateNotSynchronized)}if self.last_timestamp.get(device_id).is_some_and(|x|timestamp<x){return Err(InputEventProcessorError::NonMonotonicTimestamp)}self.last_timestamp.insert(*device_id,*timestamp);let(_,_,e)=event.normalized_input().expect("Input event must normalize");Ok(Some(ProcessedInputEvent::Input{device_id:*device_id,timestamp:*timestamp,event:e}))}
AdapterEvent::DeviceDisconnected{device_id}=>{if !self.backend_available{return Err(InputEventProcessorError::BackendUnavailable)}if !self.connected.remove(device_id){return Err(InputEventProcessorError::DeviceNotConnected)}self.awaiting_snapshot.remove(device_id);self.last_timestamp.remove(device_id);Ok(Some(ProcessedInputEvent::DeviceDisconnected{device_id:*device_id,reason:None}))}
AdapterEvent::DeviceError{device_id,message}=>{if !self.backend_available{return Err(InputEventProcessorError::BackendUnavailable)}if !self.connected.remove(device_id){return Err(InputEventProcessorError::DeviceNotConnected)}self.awaiting_snapshot.remove(device_id);self.last_timestamp.remove(device_id);Ok(Some(ProcessedInputEvent::DeviceDisconnected{device_id:*device_id,reason:Some(message)}))}
AdapterEvent::BackendError{message}=>{if !self.backend_available{return Err(InputEventProcessorError::BackendUnavailable)}self.connected.clear();self.awaiting_snapshot.clear();self.last_timestamp.clear();self.backend_available=false;Ok(Some(ProcessedInputEvent::BackendReset{message}))}
AdapterEvent::BackendRecovered=>{if self.backend_available{return Err(InputEventProcessorError::BackendAlreadyAvailable)}self.backend_available=true;Ok(Some(ProcessedInputEvent::BackendRecovered))}}}fn reject_snapshot<T>(&mut self,id:DeviceId,error:InputEventProcessorError)->Result<T,InputEventProcessorError>{self.connected.remove(&id);self.awaiting_snapshot.remove(&id);self.last_timestamp.remove(&id);Err(error)}/// Retire a session when a downstream consumer cannot apply its authoritative snapshot.
/// The ID remains retired because highest_device_id is intentionally preserved.
pub fn invalidate_device(&mut self,id:DeviceId)->bool{let was_connected=self.connected.remove(&id);self.awaiting_snapshot.remove(&id);self.last_timestamp.remove(&id);was_connected}
pub fn is_connected(&self,id:DeviceId)->bool{self.connected.contains(&id)}}
fn key(v:&InputValue)->(u8,&str){match v{InputValue::Button{input_id,..}=>(0,input_id),InputValue::Axis{axis_id,..}=>(1,axis_id),InputValue::Trigger{trigger_id,..}=>(2,trigger_id)}}
fn active(v:&InputValue)->bool{match v{InputValue::Button{input_id,pressed}=>!input_id.trim().is_empty()&&input_id.len()<=64&&*pressed,InputValue::Axis{axis_id,value}=>!axis_id.trim().is_empty()&&axis_id.len()<=64&&value.is_finite()&&(-1.0..=1.0).contains(value)&&*value!=0.0,InputValue::Trigger{trigger_id,value}=>!trigger_id.trim().is_empty()&&trigger_id.len()<=64&&value.is_finite()&&(0.0..=1.0).contains(value)&&*value!=0.0}}
#[cfg(test)]mod tests{use super::*;fn c()->AdapterEvent{AdapterEvent::DeviceConnected(crate::input_adapter::DeviceDescriptor{id:DeviceId(1),name:"test".into()})}fn s(v:Vec<InputValue>)->AdapterEvent{AdapterEvent::DeviceStateSnapshot{device_id:DeviceId(1),timestamp:Duration::ZERO,values:v}}fn i()->AdapterEvent{AdapterEvent::Input{device_id:DeviceId(1),timestamp:Duration::from_millis(1),value:InputValue::Button{input_id:"A".into(),pressed:true}}}
#[test]fn live_input_waits_for_one_valid_snapshot(){let mut p=InputEventProcessor::default();p.process(&c()).unwrap();assert_eq!(p.process(&i()),Err(InputEventProcessorError::DeviceStateNotSynchronized));p.process(&s(vec![InputValue::Button{input_id:"A".into(),pressed:true}])).unwrap();assert!(p.process(&i()).is_ok());assert_eq!(p.process(&s(vec![])),Err(InputEventProcessorError::DeviceStateAlreadySynchronized));}
#[test]fn duplicate_snapshot_retires_device(){let mut p=InputEventProcessor::default();p.process(&c()).unwrap();p.process(&s(vec![])).unwrap();assert_eq!(p.process(&s(vec![])),Err(InputEventProcessorError::DeviceStateAlreadySynchronized));assert!(!p.is_connected(DeviceId(1)));assert_eq!(p.process(&i()),Err(InputEventProcessorError::DeviceNotConnected));}
#[test]fn invalid_snapshot_retires_device_and_rejects_late_input(){let mut p=InputEventProcessor::default();p.process(&c()).unwrap();assert_eq!(p.process(&s(vec![InputValue::Button{input_id:"A".into(),pressed:false}])),Err(InputEventProcessorError::InvalidDeviceStateSnapshot));assert!(!p.is_connected(DeviceId(1)));assert_eq!(p.process(&i()),Err(InputEventProcessorError::DeviceNotConnected));let newer=AdapterEvent::DeviceConnected(crate::input_adapter::DeviceDescriptor{id:DeviceId(2),name:"test".into()});assert!(p.process(&newer).is_ok());}
#[test]
fn disconnect_and_device_error_cancel_pending_snapshot() {
    for termination in [
        AdapterEvent::DeviceDisconnected { device_id: DeviceId(1) },
        AdapterEvent::DeviceError { device_id: DeviceId(1), message: "read failed".into() },
    ] {
        let mut processor = InputEventProcessor::default();
        processor.process(&c()).unwrap();
        processor.process(&termination).unwrap();
        assert_eq!(processor.process(&s(vec![])), Err(InputEventProcessorError::DeviceNotConnected));
    }
}

#[test]
fn backend_reset_cancels_pending_snapshot_until_fresh_session() {
    let mut processor = InputEventProcessor::default();
    processor.process(&c()).unwrap();
    processor.process(&AdapterEvent::BackendError { message: "backend failed".into() }).unwrap();
    assert_eq!(processor.process(&s(vec![])), Err(InputEventProcessorError::BackendUnavailable));
    processor.process(&AdapterEvent::BackendRecovered).unwrap();
    let newer = AdapterEvent::DeviceConnected(crate::input_adapter::DeviceDescriptor {
        id: DeviceId(2), name: "reconnected".into(),
    });
    processor.process(&newer).unwrap();
    assert_eq!(processor.process(&s(vec![])), Err(InputEventProcessorError::DeviceNotConnected));
    let fresh = AdapterEvent::DeviceStateSnapshot {
        device_id: DeviceId(2), timestamp: Duration::ZERO, values: vec![],
    };
    assert!(processor.process(&fresh).is_ok());
}

#[test]fn invalid_duplicate_neutral_and_oversized_snapshots_are_rejected(){let mut p=InputEventProcessor::default();p.process(&c()).unwrap();let dup=s(vec![InputValue::Button{input_id:"A".into(),pressed:true},InputValue::Button{input_id:"A".into(),pressed:true}]);assert_eq!(p.process(&dup),Err(InputEventProcessorError::InvalidDeviceStateSnapshot));let mut p=InputEventProcessor::default();p.process(&c()).unwrap();assert_eq!(p.process(&s(vec![InputValue::Axis{axis_id:"X".into(),value:0.0}])),Err(InputEventProcessorError::InvalidDeviceStateSnapshot));let mut p=InputEventProcessor::default();p.process(&c()).unwrap();let big=s((0..129).map(|n|InputValue::Button{input_id:format!("B{n}"),pressed:true}).collect());assert_eq!(p.process(&big),Err(InputEventProcessorError::InvalidDeviceStateSnapshot));}
}