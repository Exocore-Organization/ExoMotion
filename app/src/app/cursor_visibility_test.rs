/// Actual HTTP requests without Mcp-Session-Id must not lose all cursor
/// activity. Retained HTTP and WebSocket sessions still remain independent.
#[test]
fn workspace_stateless_cursor_visibility_capture(){
    let Some(out)=std::env::var_os("EXO_CURSOR_FIX_CAPTURE").map(PathBuf::from)else{return;};
    std::fs::create_dir_all(&out).unwrap();
    use std::{io::{Read,Write},net::{TcpListener,TcpStream},sync::{Arc},time::{Duration,Instant}};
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
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let mut owner=Agent::new(port,"Setup",false);
        let project=owner.call("project_create",json!({"title":"Cursor visibility QA","width":540,"height":540,"fps":30}))["id"].as_str().unwrap().to_owned();
        owner.leave();
        let call=|name:&str,args:Value|->Value{
            let rpc=json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}});
            let r=http(port,"POST",&rpc.to_string(),"");
            serde_json::from_str::<Value>(r.split_once("\r\n\r\n").unwrap().1).unwrap()["result"].clone()
        };
        let tools=|name:&str,args:Value|{let r=call(name,args);assert_eq!(r["isError"],false,"{name}: {r}");r["structuredContent"].clone()};
        let rows=||tools("presence_list",json!({"project_id":project}))["agents"].as_array().unwrap().clone();
        assert!(rows().is_empty(),"No actual edit activity yet");
        // An HTTP client can omit the session header after initializing. A
        // readback must not manufacture an agent or refresh a shared pointer.
        let _=http(port,"POST",&json!({"jsonrpc":"2.0","id":0,"method":"initialize",
            "params":{"protocolVersion":"2025-03-26","clientInfo":{"name":"Stateless client","version":"qa"}}}).to_string(),"");
        tools("project_get",json!({"project_id":project}));assert!(rows().is_empty());
        let layer=tools("layer_add",json!({"project_id":project,"kind":"text","name":"Subtitle",
            "text":"Live editing","start_frame":0,"end_frame":120}))["layer"]["id"].as_str().unwrap().to_owned();
        let initial=rows();assert_eq!(initial.len(),1);
        assert_eq!(initial[0]["name"],"MCP shared · local");assert_eq!(initial[0]["identity"],"shared_activity");
        let shared_id=initial[0]["id"].clone();
        tools("layer_update",json!({"project_id":project,"layer_id":layer,"properties":{"position":[0.5,0.84],"scale":[0.8,0.12]}}));
        assert_eq!(rows().len(),1);assert_eq!(rows()[0]["id"],shared_id);
        let failed=call("layer_update",json!({"project_id":project,"layer_id":"missing-layer","properties":{"position":[0.4,0.4]}}));
        assert_eq!(failed["isError"],true);assert!(rows()[0]["action"].as_str().unwrap().starts_with("Failed"));
        let wrong=call("layer_update",json!({"project_id":"wrong-project","layer_id":layer,"properties":{"position":[0.2,0.2]}}));
        assert_eq!(wrong["isError"],true);
        assert!(tools("presence_list",json!({"project_id":"wrong-project"}))["agents"].as_array().unwrap().is_empty());
        assert_eq!(rows()[0]["id"],shared_id);
        let mut capture=Capture::new(Vec2::new(390.,844.));
        let mut app=MotionApp::default();app.workspace_theme=theme::WorkspaceTheme::Classic;app.theme_mode=theme::ThemeMode::Light;
        app.apply_theme(&capture.ctx);app.page=ProjectPage::Editor;
        let (p,doc)=crate::server::snapshot(crate::server::active_project).unwrap();
        app.project_name=p.title.clone();app.editor=Some(EditorState::new(p,None));app.remote.document=doc;
        app.session_sync_enabled=true;app.remote.reused_port=Some(port);
        crate::server::presence::set_visible(true).unwrap();crate::server::pet::set_visible(true).unwrap();
        let view=|id:&str|{
            let report=json!({"revision":"","sync":"","document":"","editor":{"project_id":id},
                "separate_project":true,"busy":true,
                "presence_request":crate::server::presence::display_request(),"pet_request":crate::server::pet::display_request()});
            let mut stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
            let body=report.to_string();write!(stream,"POST /api/view HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            let mut res=String::new();stream.read_to_string(&mut res).unwrap();
            assert!(res.starts_with("HTTP/1.1 200"),"{res}");
            serde_json::from_str::<Value>(res.split_once("\r\n\r\n").unwrap().1).unwrap()
        };
        let ingest=|r:Value|{
            if let Some(p)=r.get("presence"){crate::server::presence::sync_display(p);}
            if let Some(p)=r.get("pet"){crate::server::pet::sync_display(p);}
        };
        let f=view(&project);
        // This is the exact Android-style local view bridge response. It
        // contains no capability token and is scoped to the displayed project.
        assert_eq!(f["presence"]["agents"][0]["identity"],"shared_activity");
        assert_eq!(f["pet"]["phase"],"error");
        assert_eq!(f["pet"]["project_id"],project);
        ingest(f);
        capture.render(&mut app,false,vec![],None);
        let labels=capture.render(&mut app,false,vec![],Some(&out.join("cursor-stateless-failed-2d.jpg")));
        assert!(labels.iter().any(|(s,_)|s=="MCP shared · local"));
        assert!(labels.iter().any(|(s,_)|s=="FOX · CHECK"));
        // Identical view report should not replay data. A wrong editor's view
        // receives no cursor or stale error from this project.
        let w=view("wrong-project");
        assert!(w["presence"]["agents"].as_array().unwrap().is_empty());assert_eq!(w["pet"]["phase"],"sleeping");
        ingest(w);
        ingest(view(&project));
        let mut named_http=Agent::new(port,"HTTP retained",false);
        let mut named_ws=Agent::new(port,"WebSocket retained",true);
        named_http.call("presence_join",json!({"name":"HTTP retained","project_id":project}));
        named_ws.call("presence_join",json!({"name":"WebSocket retained","project_id":project}));
        named_http.call("layer_update",json!({"project_id":project,"layer_id":layer,"properties":{"color":[255,255,255,255]}}));
        named_ws.call("layer_update",json!({"project_id":project,"layer_id":layer,"properties":{"rotation":2.0}}));
        assert_eq!(rows().len(),3);
        // Import fresh authoritative project without editing a private draft.
        let p=crate::server::active_project().unwrap();
        app.editor=Some(EditorState::new(p,None));ingest(view(&project));
        capture.render(&mut app,false,vec![],None);
        let labels=capture.render(&mut app,false,vec![],Some(&out.join("cursor-mixed-2d.jpg")));
        let labels_has=|labels:&[(String,egui::Pos2)],name:&str|labels.iter().any(|(s,_)|s==name);
        for n in ["MCP shared · local","HTTP retained","WebSocket retained"]{assert!(labels_has(&labels,n),"{n} missing");}
        crate::server::presence::set_visible(false).unwrap();
        let labels=capture.render(&mut app,false,vec![],None);
        for n in ["MCP shared · local","HTTP retained","WebSocket retained"]{assert!(!labels_has(&labels,n));}
        assert!(labels.iter().any(|(s,_)|s.starts_with("FOX · ")));
        crate::server::presence::set_visible(true).unwrap();
        let labels=capture.render(&mut app,false,vec![],None);
        assert!(labels_has(&labels,"MCP shared · local"));
        let scene=tools("scene3d_build",json!({"project_id":project,"preset":"person","name":"Native visitor","end_frame":120}));
        let model=scene["layer_id"].as_str().unwrap().to_owned();
        let p=crate::server::active_project().unwrap();
        let mut state=EditorState::new(p,None);
        state.select_siblings(vec![model]).unwrap();crate::spatial::edit(&mut state);
        assert!(state.studio.is_some());
        app.editor=Some(state);ingest(view(&project));
        capture.render(&mut app,false,vec![],None);
        let labels=capture.render(&mut app,false,vec![],Some(&out.join("cursor-mixed-3d.jpg")));
        for n in ["MCP shared · local","HTTP retained","WebSocket retained"]{assert!(labels_has(&labels,n),"{n} missing in Studio");}
        assert!(labels.iter().any(|(s,_)|s.starts_with("FOX · ")));
        named_http.leave();named_ws.leave();assert_eq!(rows().len(),1);
        assert_eq!(rows()[0]["id"],shared_id);
        let report=json!({"project_id":project,"stateless_readback_no_pointer":true,"stateless_shared_pointer_stable":true,
            "real_session_pointers":2,"shared_pointer":1,"failed_edit_pointer_and_fox":true,
            "wrong_project_rejected_and_no_presence":true,"cross_process_view_snapshot":true,
            "visibility_off_on":true,"actual_native_2d_and_3d":true,"scope_count_after_disconnect":1,
            "physical_android_device_tested":false,"transport_note":"HTTP with and without retained session; genuine WebSocket; Android-style /api/view snapshot"});
        std::fs::write(out.join("cursor-fix-report.json"),report.to_string()).unwrap();
        println!("CURSOR FIX {report}");drop(server);
    });
}
