// Native QA only. The owner-supplied project stays on the local machine.
#[test]
fn workspace_wikang_s_curve_recording() {
    let Some(out)=std::env::var_os("EXO_WIKANG_CAPTURE").map(PathBuf::from) else{return;};
    let archive=PathBuf::from(std::env::var_os("EXO_WIKANG_PROJECT").expect("Native project ZIP required"));
    std::fs::create_dir_all(&out).unwrap();
    use base64::{Engine,engine::general_purpose::STANDARD};
    use std::{io::{Read,Write},net::{TcpListener,TcpStream},sync::{atomic::{AtomicBool,AtomicUsize,Ordering},Arc},time::{Duration,Instant}};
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
        fn call(&mut self,name:&str,args:Value)->Value{
            let rpc=json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}});
            let raw=match self{
                Self::Ws(socket)=>{socket.send(Message::Text(rpc.to_string().into())).unwrap();socket.read().unwrap().into_text().unwrap().to_string()},
                Self::Http(port,key)=>http(*port,"POST",&rpc.to_string(),key).split_once("\r\n\r\n").unwrap().1.to_owned(),
            };
            let v:Value=serde_json::from_str(&raw).unwrap();assert_eq!(v["result"]["isError"],false,"{name}: {v}");
            v["result"]["structuredContent"].clone()
        }
        fn leave(self){match self{
            Self::Ws(mut socket)=>{let _=socket.close(None);},
            Self::Http(port,key)=>{let _=http(port,"DELETE","",&key);}
        }}
    }

    crate::server::with_temporary_library(||{
        // Save the exact built-in Smooth S and verify its readback, before
        // any cursor display initializes. This uses the production setting.
        crate::server::presence::qa_save_smooth_s();
        let imported=crate::server::test_mcp("project_archive_import",json!({
            "data_url":format!("data:application/zip;base64,{}",STANDARD.encode(std::fs::read(&archive).unwrap()))
        }));
        assert_eq!(imported["isError"],false,"Archive import failed");
        let p=imported["structuredContent"]["id"].as_str().unwrap().to_owned();
        assert_eq!(imported["structuredContent"]["duration_frames"],780);
        let listing=crate::server::test_mcp("layer_list",json!({"project_id":p}));
        let original=listing["structuredContent"]["layers"].as_array().unwrap();
        assert_eq!(original.len(),79);
        let ids=original.iter().map(|v|(v["name"].as_str().unwrap().to_owned(),v["id"].as_str().unwrap().to_owned())).collect::<HashMap<_,_>>();
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let mut app=MotionApp::default();
        let mut capture=Capture::new(Vec2::new(428.,910.));
        app.workspace_theme=theme::WorkspaceTheme::Classic;
        app.theme_mode=theme::ThemeMode::Dark;
        app.apply_theme(&capture.ctx);
        app.install_project(&capture.ctx,crate::server::snapshot(crate::server::active_project).unwrap(),None,"Wikang Bayan native collaboration");
        app.remote.reused_port=Some(port);
        if let Some(s)=&mut app.editor{s.show_grid=false;s.inspector_open=false;s.seek(23.0);}
        // Warm real texture/font hydration before recording, not the video.
        for _ in 0..4 {capture.render(&mut app,false,vec![],None);}
        let roles=["Director","Type","Color","Layout","Editor"];
        let done=Arc::new(AtomicBool::new(false));
        let editing=Arc::new(AtomicBool::new(true));
        let commits=Arc::new(AtomicUsize::new(0));
        let origin=Instant::now();
        let mut frame_times=Vec::new();let mut max_visible=0;let mut max_layers=0;
        let mut samples_playing=0usize;let mut max_playhead=0.0_f32;
        capture.deferred=Some(Vec::new());
        let ops=std::thread::scope(|scope|{
            let wd=done.clone();let we=editing.clone();let wc=commits.clone();let p=p.clone();
            let worker=scope.spawn(move||{
                let mut peers=roles.iter().enumerate().map(|(i,name)|{
                    let mut c=Agent::new(port,name,i%2==0);
                    c.call("presence_join",json!({"name":name,"project_id":p}));c
                }).collect::<Vec<_>>();
                let nap=|ms|std::thread::sleep(Duration::from_millis(ms));
                let mut logs=Vec::new();
                // Human-like pauses leave room for the real S easing to settle;
                // all movement is production presence calls or actual edits.
                for i in 0..5 {
                    peers[i].call("presence_move",json!({"project_id":p,"x":0.15+0.16*i as f32,"y":0.3+0.08*(i%3) as f32,"action":"Reviewing closing scene"}));
                }
                nap(550);
                peers[0].call("timeline_set_playhead",json!({"project_id":p,"frame":690})); nap(500);
                logs.push(peers[1].call("layer_update",json!({"project_id":p,"layer_id":ids["06 line two"],"properties":{"color":[255,236,188,255]}})));
                wc.fetch_add(1,Ordering::Relaxed);nap(510);
                logs.push(peers[2].call("layer_update",json!({"project_id":p,"layer_id":ids["06 red underline"],"properties":{"color":[205,143,78,255]}})));
                wc.fetch_add(1,Ordering::Relaxed);nap(510);
                logs.push(peers[3].call("layer_update",json!({"project_id":p,"layer_id":ids["06 signature"],"properties":{"color":[255,237,205,255]}})));
                wc.fetch_add(1,Ordering::Relaxed);nap(510);
                peers[0].call("timeline_set_playhead",json!({"project_id":p,"frame":720}));nap(400);
                // Actual timing edits on a genuine visible underline layer.
                let split=peers[4].call("layer_split",json!({"project_id":p,"layer_id":ids["06 red underline"],"frame":720}));
                let right=split["right"]["id"].as_str().unwrap().to_owned();
                wc.fetch_add(1,Ordering::Relaxed);nap(520);
                let short=peers[4].call("layer_trim",json!({"project_id":p,"layer_id":right,"action":"trim_end","frame":760}));
                assert_eq!(short["end_frame"],760);wc.fetch_add(1,Ordering::Relaxed);nap(520);
                let long=peers[4].call("layer_trim",json!({"project_id":p,"layer_id":right,"action":"trim_end","frame":780}));
                assert_eq!(long["end_frame"],780);wc.fetch_add(1,Ordering::Relaxed);nap(520);
                let cut=peers[4].call("layer_cut",json!({"project_id":p,"layer_ids":[right],"frame":733}));
                wc.fetch_add(1,Ordering::Relaxed);nap(520);
                let uncut=peers[4].call("layer_cut",json!({"project_id":p,"layer_ids":[right],"frame":720}));
                wc.fetch_add(1,Ordering::Relaxed);nap(520);
                peers[0].call("project_settings",json!({"project_id":p,"duration_frames":780}));
                // Director, typography, color and layout take genuine review
                // passes on the photo, title, marker and signature.
                for j in 0..2 {
                    for i in 0..4{
                        let x=if j==0 {0.78-i as f32*0.14}else{0.16+i as f32*0.17};
                        let y=if j==0{0.31+i as f32*0.065}else{0.50-i as f32*0.06};
                        peers[i].call("presence_move",json!({"project_id":p,"x":x,"y":y,"action":"Checking composition"}));
                    }
                    nap(520);
                }
                peers[0].call("timeline_set_playhead",json!({"project_id":p,"frame":650}));
                nap(350);
                we.store(false,Ordering::Release);
                while !wd.load(Ordering::Acquire)&&origin.elapsed()<Duration::from_secs(45){nap(50);}
                for c in peers{c.leave();}
                json!({"split":split,"trim_short":short,"trim_long":long,"cut":cut,"restore":uncut,"other_edits":logs})
            });
            let mut playback_start=None;let mut last=Instant::now();
            loop {
                let now=Instant::now();
                app.poll_view(&capture.ctx);
                if !editing.load(Ordering::Acquire)&&playback_start.is_none(){
                    if let Some(s)=&mut app.editor{s.seek(650.0/30.0);s.inspector_open=false;s.toggle_playback();}
                    playback_start=Some(now);
                }
                capture.frame_dt=now.saturating_duration_since(last).as_secs_f32().clamp(0.001,0.2);
                last=now;
                let index=frame_times.len()+1;
                let filename=out.join(format!("frame-{index:04}.jpg"));
                frame_times.push(origin.elapsed().as_secs_f64());
                let labels=capture.render(&mut app,false,vec![],Some(&filename));
                max_visible=max_visible.max(roles.iter().filter(|r|labels.iter().any(|(s,_)|s==*r)).count());
                max_layers=max_layers.max(app.editor.as_ref().map_or(0,|s|s.layers.len()));
                if playback_start.is_some(){if let Some(state)=&app.editor {if state.playing {samples_playing+=1;} max_playhead=max_playhead.max(state.playhead_sec);}}
                if playback_start.is_some_and(|t|t.elapsed()>Duration::from_secs_f32(4.8))||origin.elapsed()>Duration::from_secs(40){break;}
                let next=origin+Duration::from_secs_f64(index as f64/60.0);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            done.store(true,Ordering::Release);worker.join().unwrap()
        });
        let elapsed=origin.elapsed().as_secs_f64();
        capture.flush_deferred();
        let mut list=String::new();
        for (i,t) in frame_times.iter().enumerate(){
            let dur=frame_times.get(i+1).copied().unwrap_or(elapsed)-t;
            list.push_str(&format!("file 'frame-{:04}.jpg'\nduration {:.6}\n",i+1,dur.max(0.001)));
        }
        list.push_str(&format!("file 'frame-{:04}.jpg'\n",frame_times.len()));
        std::fs::write(out.join("frames.ffconcat"),format!("ffconcat version 1.0\n{list}")).unwrap();
        let snapshot=crate::server::active_project().unwrap();
        let final_count=snapshot.metadata["exoalign.editor.layers"].as_array().unwrap().len();
        assert_eq!(final_count,80);
        assert_eq!(commits.load(Ordering::Relaxed),8);
        assert_eq!(max_visible,5);
        assert!(max_layers>=80);
        assert!(samples_playing>0);assert!(max_playhead>=24.0,"real playhead must advance");
        let report=json!({"title":snapshot.title,"original_layers":79,"final_layers":final_count,"real_edit_operations":8,"max_visible_cursors":max_visible,
            "role_sessions":5,"ws":3,"http":2,"smooth_s_control":[0.76,0.0,0.24,1.0],"curve":"production native setting",
            "actual_sampled_frames":frame_times.len(),"wall_clock_seconds":elapsed,"captured_fps":frame_times.len() as f64/elapsed,
            "playback_samples":samples_playing,"max_playhead_sec":max_playhead,"theme":"Classic native mobile","native_timing_ops":ops});
        std::fs::write(out.join("report.json"),report.to_string()).unwrap();
        println!("WIKANG NATIVE CAPTURE {report}");
        drop(server);
    });
}
