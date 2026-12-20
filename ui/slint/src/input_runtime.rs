//! Ограниченный цикл обработки ввода и диагностика без зависимости от UI.
use std::collections::HashSet;
use crate::action_router::RoutedActionSink;
use crate::app_session::ApplicationSession;
use crate::input_adapter::{DeviceId, DeviceIdAllocator, InputAdapter, InputQueueDiagnostics};
use crate::input_event_dispatcher::{DispatchError, DispatchOutcome, InputEventDispatcher};
use crate::input_mapping::InputMappingProfile;
use crate::mode::UiMode;
#[derive(Clone,Debug,Default,Eq,PartialEq)]
pub struct InputRuntimeDiagnostics {
 pub events_processed:u64,pub mapped_inputs:u64,pub unmapped_inputs:u64,pub rejected_events:u64,
 pub device_connections:u64,pub device_disconnects:u64,pub device_errors:u64,pub backend_errors:u64,
 pub backend_recoveries:u64,pub reconnects:u64,pub connected_devices:usize,pub backend_available:bool,
 pub last_error:Option<String>,pub queue:Option<InputQueueDiagnostics>,
}
#[derive(Clone,Debug,Default,Eq,PartialEq)]
pub struct DispatchBatchReport {pub outcomes:Vec<DispatchOutcome>,pub error:Option<DispatchError>,pub queue_empty:bool,pub budget_exhausted:bool}
pub struct InputRuntime {dispatcher:InputEventDispatcher,diagnostics:InputRuntimeDiagnostics,connected:HashSet<DeviceId>,reconnect_pending:bool,device_ids:DeviceIdAllocator}
impl Default for InputRuntime {fn default()->Self{Self{dispatcher:InputEventDispatcher::default(),diagnostics:InputRuntimeDiagnostics{backend_available:true,..Default::default()},connected:HashSet::new(),reconnect_pending:false,device_ids:DeviceIdAllocator::default()}}}
impl InputRuntime {
 pub fn diagnostics(&self)->&InputRuntimeDiagnostics{&self.diagnostics}
 /// Shared allocator for adapters created or restarted during this runtime's lifetime.
 pub fn device_id_allocator(&self)->DeviceIdAllocator{self.device_ids.clone()}
 fn record(&mut self,o:&DispatchOutcome){
  let d=&mut self.diagnostics;
  match o {
   DispatchOutcome::NoEvent=>{},
   DispatchOutcome::DeviceConnected{device_id}=>{d.events_processed=d.events_processed.saturating_add(1);d.device_connections=d.device_connections.saturating_add(1);if self.reconnect_pending{d.reconnects=d.reconnects.saturating_add(1);self.reconnect_pending=false;}self.connected.insert(*device_id);},
   DispatchOutcome::DeviceStateSynchronized{..}=>{d.events_processed=d.events_processed.saturating_add(1);},
   DispatchOutcome::InputMapped=>{d.events_processed=d.events_processed.saturating_add(1);d.mapped_inputs=d.mapped_inputs.saturating_add(1);},
   DispatchOutcome::InputUnmapped=>{d.events_processed=d.events_processed.saturating_add(1);d.unmapped_inputs=d.unmapped_inputs.saturating_add(1);},
   DispatchOutcome::DeviceDisconnected{device_id,reason}=>{d.events_processed=d.events_processed.saturating_add(1);d.device_disconnects=d.device_disconnects.saturating_add(1);if reason.is_some(){d.device_errors=d.device_errors.saturating_add(1);}self.connected.remove(device_id);self.reconnect_pending=true;},
   DispatchOutcome::BackendReset{message}=>{d.events_processed=d.events_processed.saturating_add(1);d.backend_errors=d.backend_errors.saturating_add(1);d.backend_available=false;d.last_error=Some(message.clone());self.connected.clear();self.reconnect_pending=true;},
   DispatchOutcome::BackendRecovered=>{d.events_processed=d.events_processed.saturating_add(1);d.backend_recoveries=d.backend_recoveries.saturating_add(1);d.backend_available=true;},
  } d.connected_devices=self.connected.len();
 }
 /// Ограничивает один проход; частичный результат сохраняется при последующей ошибке.
 pub fn dispatch_batch<A:InputAdapter,S:RoutedActionSink>(&mut self,a:&mut A,p:&InputMappingProfile,m:UiMode,app:Option<&ApplicationSession>,sink:&mut S,max:usize)->DispatchBatchReport{
  self.diagnostics.queue=a.queue_diagnostics();let mut r=DispatchBatchReport::default();if max==0{r.budget_exhausted=true;return r;}
  for _ in 0..max{match self.dispatcher.dispatch_next(a,p,m,app,sink){
   Ok(DispatchOutcome::NoEvent)=>{r.queue_empty=true;break;},
   Ok(o)=>{self.record(&o);r.outcomes.push(o);},
   Err(e)=>{self.diagnostics.rejected_events=self.diagnostics.rejected_events.saturating_add(1);self.diagnostics.last_error=Some(format!("{e:?}"));r.error=Some(e);break;}
  }}
  self.diagnostics.queue=a.queue_diagnostics();if !r.queue_empty&&r.error.is_none()&&r.outcomes.len()==max{r.budget_exhausted=true;}r
 }
}
#[cfg(test)]
mod tests{
 use super::{InputRuntime,DispatchError};use crate::action_router::{RoutedActionSink,RoutingError};
 use crate::input_adapter::{AdapterEvent,DeviceDescriptor,DeviceId,FakeInputAdapter,InputAdapter,InputValue};
 use crate::input_mapping::{InputMappingProfile,SemanticInputEvent};use crate::mode::UiMode;
 use std::{collections::VecDeque,time::Duration};
 const PROFILE:&str=include_str!("../../../hardware/input-mappings/morph-generic-example.json");
 #[derive(Default)]struct Sink{events:usize,resets:usize}impl RoutedActionSink for Sink{fn on_system_event(&mut self,_:SemanticInputEvent<'_>){self.events+=1;}fn on_shell_event(&mut self,_:SemanticInputEvent<'_>){self.events+=1;}fn on_application_event(&mut self,_:SemanticInputEvent<'_>){self.events+=1;}fn on_backend_reset(&mut self){self.resets+=1;}fn on_device_reset(&mut self,_:DeviceId){}}
 struct Queue(VecDeque<AdapterEvent>);impl InputAdapter for Queue{fn poll_event(&mut self)->Option<AdapterEvent>{self.0.pop_front()}fn shutdown(&mut self){}}
 fn profile()->InputMappingProfile{InputMappingProfile::from_json(PROFILE).unwrap()}fn dev(id:u64)->DeviceDescriptor{DeviceDescriptor{id:DeviceId(id),name:"test".into()}}
 #[test]fn runtime_preserves_device_ids_across_backend_replacement(){
  let runtime=InputRuntime::default();
  let first_backend=runtime.device_id_allocator();
  assert_eq!(first_backend.allocate(),Ok(DeviceId(1)));
  let replacement_backend=runtime.device_id_allocator();
  assert_eq!(replacement_backend.allocate(),Ok(DeviceId(2)));
  assert_eq!(first_backend.allocate(),Ok(DeviceId(3)));
 }
 #[test]
 fn runtime_recovery_uses_shared_ids_and_restores_held_control_across_backend_replacement(){
  let mut runtime=InputRuntime::default();
  let allocator=runtime.device_id_allocator();
  let first_id=allocator.allocate().unwrap();
  let mut first_backend=FakeInputAdapter::default();
  first_backend.connect(DeviceDescriptor{id:first_id,name:"test-controller".into()}).unwrap();
  first_backend.input(first_id,Duration::from_millis(1),InputValue::Button{input_id:"BTN_MENU".into(),pressed:true}).unwrap();
  first_backend.fail_backend("temporary backend failure".into()).unwrap();
  first_backend.recover_backend().unwrap();

  let mut sink=Sink::default();
  let first=runtime.dispatch_batch(&mut first_backend,&profile(),UiMode::ConsoleGame,None,&mut sink,16);
  assert!(first.error.is_none());
  assert!(first.queue_empty);
  assert_eq!(first.outcomes.len(),6);

  let second_id=allocator.allocate().unwrap();
  assert_eq!(first_id,DeviceId(1));
  assert_eq!(second_id,DeviceId(2));
  let mut replacement_backend=FakeInputAdapter::default();
  replacement_backend.connect_with_snapshot(
   DeviceDescriptor{id:second_id,name:"test-controller".into()},
   Duration::ZERO,
   vec![InputValue::Button{input_id:"BTN_MENU".into(),pressed:true}],
  ).unwrap();
  let replacement=runtime.dispatch_batch(&mut replacement_backend,&profile(),UiMode::ConsoleGame,None,&mut sink,8);
  assert!(replacement.error.is_none());
  assert!(replacement.queue_empty);
  assert_eq!(replacement.outcomes.len(),2);

  let diagnostics=runtime.diagnostics();
  assert_eq!(diagnostics.backend_errors,1);
  assert_eq!(diagnostics.backend_recoveries,1);
  assert_eq!(diagnostics.reconnects,1);
  assert_eq!(diagnostics.connected_devices,1);
  assert!(diagnostics.backend_available);
  assert_eq!(sink.events,3,"initial press, fail-safe release, and replacement snapshot press must all be routed");
  assert_eq!(sink.resets,1);
 }
 #[test]
 fn runtime_consumes_spsc_transport_through_input_adapter_contract(){
  let(mut producer,mut consumer)=crate::input_transport::spsc_input_queue(8).unwrap();
  let device=dev(42);
  assert_eq!(producer.try_publish(AdapterEvent::DeviceConnected(device.clone())),crate::input_transport::PublishOutcome::Published);
  assert_eq!(producer.try_publish(AdapterEvent::DeviceStateSnapshot{
   device_id:device.id,timestamp:Duration::ZERO,
   values:vec![InputValue::Button{input_id:"BTN_MENU".into(),pressed:true}],
  }),crate::input_transport::PublishOutcome::Published);
  assert_eq!(producer.try_publish(AdapterEvent::Input{
   device_id:device.id,timestamp:Duration::from_millis(1),
   value:InputValue::Button{input_id:"BTN_MENU".into(),pressed:false},
  }),crate::input_transport::PublishOutcome::Published);

  let(mut runtime,mut sink)=(InputRuntime::default(),Sink::default());
  let report=runtime.dispatch_batch(&mut consumer,&profile(),UiMode::ConsoleGame,None,&mut sink,8);
  assert!(report.error.is_none());
  assert!(report.queue_empty);
  assert_eq!(report.outcomes.len(),3);
  assert_eq!(sink.events,2,"snapshot press and subsequent release must both be routed");

  consumer.shutdown();
  assert!(producer.shutdown_requested());
 }
 #[test]fn bounded_batch_and_empty_queue(){let mut a=FakeInputAdapter::default();a.connect(dev(1)).unwrap();a.input(DeviceId(1),Duration::from_millis(1),InputValue::Button{input_id:"BTN_MENU".into(),pressed:true}).unwrap();let(mut r,mut s)=(InputRuntime::default(),Sink::default());let x=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,1);assert_eq!(x.outcomes.len(),1);assert!(x.budget_exhausted&&!x.queue_empty);let y=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,8);assert_eq!(y.outcomes.len(),2);assert!(y.queue_empty&&!y.budget_exhausted);assert_eq!(s.events,1);}
 #[test]fn partial_progress_survives_routing_error(){let mut a=Queue(VecDeque::from(vec![AdapterEvent::DeviceConnected(dev(1)),AdapterEvent::DeviceStateSnapshot{device_id:DeviceId(1),timestamp:Duration::ZERO,values:vec![]},AdapterEvent::Input{device_id:DeviceId(1),timestamp:Duration::from_millis(1),value:InputValue::Axis{axis_id:"STICK_LEFT_X".into(),value:0.5}}]));let(mut r,mut s)=(InputRuntime::default(),Sink::default());let x=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,8);assert_eq!(x.outcomes.len(),2);assert_eq!(x.error,Some(DispatchError::Routing(RoutingError::NoForegroundApplication)));assert_eq!(r.diagnostics().events_processed,2);assert_eq!(r.diagnostics().rejected_events,1);assert_eq!(r.diagnostics().connected_devices,1);assert!(!x.queue_empty);}
 #[test]fn backend_diagnostics_track_recovery(){let mut a=FakeInputAdapter::default();a.connect(dev(1)).unwrap();a.fail_backend("backend lost".into()).unwrap();a.recover_backend().unwrap();let(mut r,mut s)=(InputRuntime::default(),Sink::default());let x=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,8);assert_eq!(x.outcomes.len(),4);let d=r.diagnostics();assert_eq!((d.backend_errors,d.backend_recoveries,d.connected_devices),(1,1,0));assert!(d.backend_available);assert_eq!(d.last_error.as_deref(),Some("backend lost"));}
 #[test]fn queue_metrics_are_exposed_through_runtime(){let mut a=FakeInputAdapter::default();a.connect(dev(1)).unwrap();a.input(DeviceId(1),Duration::from_millis(1),InputValue::Axis{axis_id:"STICK_LEFT_X".into(),value:0.2}).unwrap();a.input(DeviceId(1),Duration::from_millis(2),InputValue::Axis{axis_id:"STICK_LEFT_X".into(),value:0.8}).unwrap();let(mut r,mut s)=(InputRuntime::default(),Sink::default());let report=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,1);assert_eq!(report.outcomes.len(),1);let q=r.diagnostics().queue.unwrap();assert_eq!(q.depth,2);assert_eq!(q.capacity,256);assert_eq!(q.high_water_mark,3);assert_eq!(q.coalesced_events,1);}

 #[test]fn queue_overflow_reaches_runtime_diagnostics_as_backend_failure(){
  let mut a=FakeInputAdapter::default();a.connect(dev(1)).unwrap();
  for index in 0..254u64{
   a.input(DeviceId(1),Duration::from_millis(index+1),InputValue::Button{input_id:format!("BTN_{index}"),pressed:true}).unwrap();
  }
  assert_eq!(a.input(DeviceId(1),Duration::from_millis(255),InputValue::Button{input_id:"OVERFLOW".into(),pressed:true}),Err(crate::input_adapter::AdapterError::QueueOverflow));
  let(mut r,mut s)=(InputRuntime::default(),Sink::default());
  let report=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,300);
  assert!(report.error.is_none());assert!(report.queue_empty);
  let d=r.diagnostics();assert_eq!(d.backend_errors,1);assert!(!d.backend_available);assert_eq!(d.connected_devices,0);assert_eq!(s.resets,1);
  let q=d.queue.unwrap();assert_eq!(q.overflow_count,1);assert_eq!(q.rejected_events,1);assert_eq!(q.high_water_mark,257);assert_eq!(q.depth,0);
 }
 #[test]fn zero_budget_does_not_consume(){let mut a=FakeInputAdapter::default();a.connect(dev(1)).unwrap();let(mut r,mut s)=(InputRuntime::default(),Sink::default());let x=r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,0);assert!(x.budget_exhausted&&x.outcomes.is_empty());assert_eq!(r.dispatch_batch(&mut a,&profile(),UiMode::ConsoleGame,None,&mut s,1).outcomes.len(),1);}
}
