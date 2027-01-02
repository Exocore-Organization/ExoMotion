/// Three independent network sessions edit different layers of the exact same
/// saved project at a barrier while the native Studio remains open. Rejected
/// optimistic scene writes are reported and only retried after readback.
#[test]
fn workspace_mixed_dimension_collaboration(){
    let Some(out)=std::env::var_os("EXO_MIXED_CAPTURE").map(PathBuf::from)else{return;};
    std::fs::create_dir_all(&out).unwrap();
    use base64::{Engine,engine::general_purpose::STANDARD};
    use std::{io::{Read,Write},net::{TcpListener,TcpStream},sync::{atomic::{AtomicUsize,Ordering},Arc},time::{Duration,Instant}};
    use tungstenite::{Message,WebSocket};
    fn http(port:u16,method:&str,body:&str,session:&str)->String {
        let mut stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let session=if session.is_empty(){String::new()}else{format!("Mcp-Session-Id: {session}\r\n")};
        write!(stream,"{method} /mcp HTTP/1.1\r\nHost: localhost:{port}\r\n{session}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut reply=String::new(); stream.read_to_string(&mut reply).unwrap();reply
    }
    enum Agent { Ws(Box<WebSocket<TcpStream>>), Http(u16,String) }
    impl Agent {
        fn new(port:u16,name:&str,ws:bool)->Self{
            let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","clientInfo":{"name":name,"version":"qa"}}});
            if ws{
                let stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
                let (mut socket,_)=tungstenite::client(format!("ws://127.0.0.1:{port}/mcp/ws"),stream).unwrap();
                socket.send(Message::Text(init.to_string().into())).unwrap();
                let v:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
                assert_eq!(v["id"],1);Self::Ws(Box::new(socket))
            }else{
                let reply=http(port,"POST",&init.to_string(),"");
                let key=reply.lines().find_map(|l|l.strip_prefix("Mcp-Session-Id: ")).unwrap().to_owned();
                Self::Http(port,key)
            }
        }
        fn raw(&mut self,name:&str,args:Value)->Value{
            let rpc=json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}});
            let raw=match self{
                Self::Ws(socket)=>{socket.send(Message::Text(rpc.to_string().into())).unwrap();socket.read().unwrap().into_text().unwrap().to_string()},
                Self::Http(port,key)=>http(*port,"POST",&rpc.to_string(),key).split_once("\r\n\r\n").unwrap().1.to_owned(),
            };
            let v:Value=serde_json::from_str(&raw).unwrap();v["result"].clone()
        }
        fn call(&mut self,name:&str,args:Value)->Value {
            let r=self.raw(name,args);assert_eq!(r["isError"],false,"{name}: {r}");r["structuredContent"].clone()
        }
        fn scene_write(&mut self,name:&str,mut args:Value,retries:&std::sync::atomic::AtomicUsize)->Value {
            for _ in 0..12 {
                let r=self.raw(name,args.clone());
                if r["isError"]==false {let value=r["structuredContent"].clone();assert_eq!(value["committed"],true);return value;}
                let e=r["structuredContent"]["error"]["code"].as_str().unwrap_or("");
                let body=r["content"][0]["text"].as_str().unwrap_or("");
                assert!(matches!(e,"stale_revision"|"busy")||body.contains("Project changed during edit")||body.contains("Studio busy"),"Unexpected failed scene write: {r}");
                retries.fetch_add(1,Ordering::Relaxed);
                // The rejected write did not commit. Re-read the exact active
                // project and scene revision, never blindly resend an unknown write.
                std::thread::sleep(Duration::from_millis(75));
                let fresh=self.raw("scene3d_list",json!({"project_id":args["project_id"]}));
                if fresh["isError"]==false {
                    let f=&fresh["structuredContent"];
                    assert_eq!(f["project_id"],args["project_id"]);
                    args["revision"]=f["revision"].clone();
                }else {args.as_object_mut().unwrap().remove("revision");}
            }
            panic!("Scene write did not commit after bounded retries")
        }
        fn leave(self){match self{
            Self::Ws(mut socket)=>{let _=socket.close(None);},
            Self::Http(port,key)=>{let _=http(port,"DELETE","",&key);}
        }}
    }

    crate::server::with_temporary_library(|| {
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let mut art=Agent::new(port,"3D artist · WS",true);
        let mut captions=Agent::new(port,"Subtitles · HTTP",false);
        let mut sound=Agent::new(port,"Audio · WS",true);
        let project=art.call("project_create",json!({"title":"Mixed workspace collaboration","width":540,"height":540,"fps":30}))["id"].as_str().unwrap().to_owned();
        art.call("project_settings",json!({"project_id":project,"duration_frames":120}));
        let park=art.call("scene3d_build",json!({"project_id":project,"preset":"park","name":"Live 3D park","end_frame":120}));
        assert_eq!(park["project_id"],project);
        let layer=park["layer_id"].as_str().unwrap().to_owned();
        let first=park["stats"]["triangles"].as_u64().unwrap();
        let original_revision=park["revision"].clone();
        for (client,name) in [(&mut art,"3D artist · WS"),(&mut captions,"Subtitles · HTTP"),(&mut sound,"Audio · WS")] {
            client.call("presence_join",json!({"name":name,"project_id":project}));
        }
        crate::server::pet::set_visible(true).unwrap();
        crate::server::presence::set_visible(true).unwrap();
        let mut app=MotionApp::default();let mut capture=Capture::new(Vec2::new(390.,844.));
        app.workspace_theme=theme::WorkspaceTheme::Exocore;app.theme_mode=theme::ThemeMode::Dark;
        app.apply_theme(&capture.ctx);app.page=ProjectPage::Editor;
        let (p,doc)=crate::server::snapshot(crate::server::active_project).unwrap();
        let mut st=EditorState::new(p,None);
        st.select_siblings(vec![layer.clone()]).unwrap();crate::spatial::edit(&mut st);
        assert!(st.studio.is_some());
        app.editor=Some(st);app.remote.document=doc;app.session_sync_enabled=true;
        app.project_name="Mixed workspace collaboration".into();
        // The normal view bridge and receive handler, not a mock state.
        let sync=|app:&mut MotionApp,ctx:&egui::Context|{
            let report=json!({"revision":app.remote.revision,"sync":app.remote.sync,"document":app.remote.document,
                "editor":{"project_id":project,"studio_open":app.editor.as_ref().is_some_and(|s|s.studio.is_some())},
                "separate_project":true,"busy":false});
            app.receive_view(ctx,crate::server::poll_view(report).unwrap());
        };
        sync(&mut app,&capture.ctx);
        capture.render(&mut app,false,vec![],None);
        capture.render(&mut app,false,vec![],None);
        let screenshot=out.join("mixed-studio-before.jpg");
        capture.render(&mut app,false,vec![],Some(&screenshot));
        let start=Instant::now();let mut times=Vec::<f64>::new();
        capture.deferred=Some(Vec::new());capture.frame_dt=1./30.;
        let mut max_peers=0usize;
        let peers=["3D artist · WS","Subtitles · HTTP","Audio · WS"];
        let barrier=Arc::new(std::sync::Barrier::new(3));
        let retries=Arc::new(AtomicUsize::new(0));
        let finished=Arc::new(AtomicUsize::new(0));
        let stages=std::thread::scope(|scope|{
            let a=barrier.clone();let b=finished.clone();let failed=retries.clone();let pr=project.clone();let lid=layer.clone();
            let studio=scope.spawn(move||{
                a.wait();
                let person=art.scene_write("scene3d_build",json!({"project_id":pr,"layer_id":lid,"preset":"person",
                    "asset_name":"Garden visitor","position":[-0.32,0.14,0.23],"scale":0.45}),&failed);
                let n=person["stats"]["triangles"].as_u64().unwrap();assert!(n>first);
                let arm=person["parts"].as_array().unwrap().iter().find(|p|p["name"]=="Upper arm L").unwrap()["part"].as_u64().unwrap() as usize;
                let edit=art.scene_write("scene3d_edit",json!({"project_id":pr,"layer_id":lid,
                    "actions":[{"op":"camera","frame":0,"rotation":[-22,-25,0],"lens":55},
                               {"op":"transform","part":arm,"frame":0,"rotation":[25,0,-25]}]}),&failed);
                assert_eq!(edit["project_id"],pr);assert_eq!(edit["stats"]["triangles"],n);
                art.call("pet_update",json!({"phase":"editing","message":"3D camera and joints saved","project_id":pr}));
                b.fetch_add(1,Ordering::Release);
                (art,n,arm)
            });
            let a=barrier.clone();let b=finished.clone();let pr=project.clone();
            let text=scope.spawn(move||{
                a.wait();
                let first=captions.call("layer_add",json!({"project_id":pr,"kind":"text","name":"Subtitle 01",
                    "text":"Welcome to the park","start_frame":0,"end_frame":60,"color":[255,255,255,255]}))["layer"]["id"].as_str().unwrap().to_owned();
                captions.call("layer_update",json!({"project_id":pr,"layer_id":first,
                    "properties":{"position":[0.5,0.88],"scale":[0.86,0.09]}}));
                let second=captions.call("layer_add",json!({"project_id":pr,"kind":"text","name":"Subtitle 02",
                    "text":"A new visitor arrives","start_frame":60,"end_frame":120,"color":[255,255,255,255]}))["layer"]["id"].as_str().unwrap().to_owned();
                captions.call("layer_update",json!({"project_id":pr,"layer_id":second,
                    "properties":{"position":[0.5,0.88],"scale":[0.86,0.09]}}));
                b.fetch_add(1,Ordering::Release);
                (captions,first,second)
            });
            let a=barrier.clone();let b=finished.clone();let pr=project.clone();
            let audio=scope.spawn(move||{
                a.wait();
                // Real AAC source already used by the repository's native
                // media tests. Not third-party music, and no external fetch.
                let sample=include_bytes!("../server/tests/silent.mp4");
                let receipt=sound.call("audio_track_add",json!({"project_id":pr,"name":"Original audio fixture",
                    "data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(sample)),"frame":12}));
                assert_eq!(receipt["frame"],12);assert_eq!(receipt["mime"],"audio/mp4");
                let id=receipt["layer_id"].as_str().unwrap().to_owned();
                sound.call("layer_update",json!({"project_id":pr,"layer_id":id,"properties":{"volume":42.0}}));
                sound.call("marker_add",json!({"project_id":pr,"frame":60}));
                b.fetch_add(1,Ordering::Release);
                (sound,id)
            });
            let mut last_sync=Instant::now();let mut post=None;
            loop{
                if last_sync.elapsed()>=Duration::from_millis(100){
                    sync(&mut app,&capture.ctx);last_sync=Instant::now();
                }
                assert!(app.editor.as_ref().unwrap().studio.is_some(),"Studio closed during independent timeline edits");
                let f=times.len();let t=Instant::now();
                let labels=capture.render(&mut app,false,vec![],Some(&out.join(format!("mixed-frame-{f:04}.jpg"))));
                max_peers=max_peers.max(peers.iter().filter(|p|labels.iter().any(|(s,_)|s==*p)).count());
                times.push(start.elapsed().as_secs_f64());
                if finished.load(Ordering::Acquire)==3&&post.is_none(){post=Some(Instant::now());}
                if post.is_some_and(|p|p.elapsed()>Duration::from_secs(2))||start.elapsed()>Duration::from_secs(45){break;}
                std::thread::sleep(Duration::from_millis(33).saturating_sub(t.elapsed()));
            }
            (studio.join().unwrap(),text.join().unwrap(),audio.join().unwrap())
        });
        let ((mut art,triangles,arm),(mut captions,first_caption,second_caption),(mut sound,audio))=stages;
        assert_eq!(finished.load(Ordering::Acquire),3);
        // Ensure current saved scene AND other layers are observed by the same
        // open, clean Studio. Verify exact layer IDs, timing, text and audio.
        for _ in 0..4 {sync(&mut app,&capture.ctx);capture.render(&mut app,false,vec![],None);}
        let local=app.editor.as_ref().unwrap();assert_eq!(local.project.id,project);
        let open=local.studio.as_ref().expect("Studio remained open");
        assert_eq!(open.mcp_geometry_stats()["triangles"],triangles);
        let (cam,joint)=open.mcp_test_pose(arm);
        assert_eq!(&cam[..2],&[-22.,-25.]);assert_eq!(joint,Some([25.,0.,-25.]));
        let l1=local.layers.iter().find(|l|l.id==first_caption).unwrap();
        let l2=local.layers.iter().find(|l|l.id==second_caption).unwrap();
        assert_eq!(l1.text,"Welcome to the park");assert_eq!(l2.text,"A new visitor arrives");
        assert_eq!((local.frame(l1.start_sec),local.frame(l1.end_sec)),(0,60));
        assert_eq!((local.frame(l2.start_sec),local.frame(l2.end_sec)),(60,120));
        let a=local.layers.iter().find(|l|l.id==audio).unwrap();
        assert!(crate::audio::is_audio(a));assert_eq!(a.volume,42.);assert_eq!(local.frame(a.start_sec),12);
        assert_eq!(local.layers.len(),4);
        assert_eq!(max_peers,3,"all three real named clients should be visible");
        art.call("pet_update",json!({"phase":"done","message":"3D, subtitles and audio verified","project_id":project}));
        let proof=out.join("mixed-studio-verified.jpg");
        // Native proof screenshot and visible real clients while Studio is open.
        capture.render(&mut app,false,vec![],Some(&proof));
        capture.flush_deferred();
        let mut concat=String::from("ffconcat version 1.0\n");
        for i in 0..times.len(){
            let dt=times.get(i+1).map_or(1./30.,|n|*n-times[i]);
            concat.push_str(&format!("file 'mixed-frame-{i:04}.jpg'\noption framerate 1000\nduration {:.6}\n",dt.max(0.001)));
        }
        concat.push_str(&format!("file 'mixed-frame-{:04}.jpg'\noption framerate 1000\n",times.len()-1));
        std::fs::write(out.join("mixed-frames.ffconcat"),concat).unwrap();
        // Direct readback from the authoritative persisted native project.
        let stored=art.call("scene3d_get",json!({"project_id":project,"layer_id":layer,"frame":0}));
        assert_eq!(stored["project_id"],project);assert_eq!(stored["stats"]["triangles"],triangles);
        let snapshot=crate::server::active_project().unwrap();assert_eq!(snapshot.id,project);
        let saved=snapshot.metadata["exoalign.editor.layers"].as_array().unwrap();
        assert_eq!(saved.len(),4);
        for id in [&layer,&first_caption,&second_caption,&audio] {assert!(saved.iter().any(|l|l["id"]==id.as_str()));}
        let audio_saved=saved.iter().find(|l|l["id"]==audio).unwrap();
        assert_eq!(audio_saved["volume"],42.);
        let expected_audio=crate::audio::soundtrack(include_bytes!("../server/tests/silent.mp4")).unwrap();
        assert!(snapshot.media.iter().any(|asset|crate::audio::bytes(&asset.uri).is_ok_and(|bytes|bytes==expected_audio)),
            "Embedded audio bytes must survive concurrent scene commits");
        // An explicit stale revision is rejected (not silently overwritten).
        let stale=art.raw("scene3d_edit",json!({"project_id":project,"layer_id":layer,"revision":original_revision,
            "actions":[{"op":"camera","frame":0,"rotation":[70,70,0]}]}));
        assert_eq!(stale["isError"],true);
        assert_eq!(art.call("scene3d_get",json!({"project_id":project,"layer_id":layer,"frame":0}))["stats"]["triangles"],triangles);
        // The user intentionally opens the main 2D workspace of the same
        // authoritative project; all three independent main layers appear here.
        let mut main=MotionApp::default();main.workspace_theme=theme::WorkspaceTheme::Classic;
        main.theme_mode=theme::ThemeMode::Dark;main.apply_theme(&capture.ctx);
        main.page=ProjectPage::Editor;main.project_name=snapshot.title.clone();
        let mut state=EditorState::new(snapshot.clone(),None);
        state.seek(0.7);state.inspector_open=false;main.editor=Some(state);
        capture.render(&mut main,false,vec![],None);
        capture.render(&mut main,false,vec![],Some(&out.join("mixed-main-timeline.jpg")));
        // Local unsaved 3D draft safety remains intact even when a DIFFERENT
        // main-project layer is written remotely. The remote commit persists;
        // refresh waits rather than erasing the human's unsaved geometry.
        app.editor.as_mut().unwrap().studio.as_mut().unwrap().mcp_test_local_edit();
        captions.call("layer_update",json!({"project_id":project,"layer_id":second_caption,
            "properties":{"text":"A visitor waves hello"}}));
        sync(&mut app,&capture.ctx);
        let protected=app.editor.as_ref().unwrap().studio.as_ref().unwrap();
        assert!(!protected.mcp_follow_ready());assert_eq!(protected.mcp_geometry_stats()["triangles"],triangles);
        let final_snapshot=crate::server::active_project().unwrap();assert_eq!(final_snapshot.id,project);
        let final_layers=final_snapshot.metadata["exoalign.editor.layers"].as_array().unwrap();
        assert_eq!(final_layers.len(),4);
        assert_eq!(final_layers.iter().find(|l|l["id"]==second_caption).unwrap()["text"],"A visitor waves hello");
        assert!(final_layers.iter().any(|l|l["id"]==audio&&l["volume"]==42.));
        assert!(final_layers.iter().any(|l|l["id"]==layer));
        let report=json!({"project_id":project,"same_project":true,"client_transports":["WebSocket","HTTP","WebSocket"],
            "simultaneous_start_barrier":3,"three_named_cursors":max_peers,"native_scene_first_triangles":first,
            "native_scene_final_triangles":triangles,"camera":[-22,-25,0],"joint":[25,0,-25],
            "saved_layer_ids":[layer,first_caption,second_caption,audio],"native_2d_subtitles":2,"native_audio_tracks":1,
            "audio_frame":12,"audio_volume":42.0,"audio_fixture":"repository AAC test fixture (not a music or speech quality test)",
            "scene_retryable_conflicts":retries.load(Ordering::Relaxed),"explicit_stale_revision_rejected":true,
            "open_studio_live_refresh":true,"unsaved_human_draft_protected":true,"remote_2d_update_during_draft_saved":true,
            "samples":times.len(),"capture_seconds":times.last().unwrap()-times[0],
            "workspace_caveat":"Studio displays its object timeline, not the full project subtitle/audio timeline. Main-project changes persist and can be inspected in the 2D timeline view; the user cannot see both full panels at once on mobile."});
        std::fs::write(out.join("mixed-report.json"),report.to_string()).unwrap();
        println!("MIXED COLLABORATION {report}");
        art.leave();captions.leave();sound.leave();drop(server);
    });
}
