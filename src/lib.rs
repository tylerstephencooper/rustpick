use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Document, Event, FileReader, HtmlCanvasElement, HtmlElement, HtmlImageElement, HtmlInputElement, PointerEvent};

#[derive(Clone, Copy)]
struct Color { r: u8, g: u8, b: u8, a: f64 }

impl Color {
    fn hex(self) -> String { format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b) }
    fn hex8(self) -> String { format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, (self.a.clamp(0.0,1.0)*255.0).round() as u8) }
    fn rgb(self) -> String { format!("rgb({}, {}, {})", self.r, self.g, self.b) }
    fn rgba(self) -> String { format!("rgba({}, {}, {}, {:.2})", self.r, self.g, self.b, self.a) }
    fn cmyk(self) -> String {
        let r = self.r as f64 / 255.0; let g = self.g as f64 / 255.0; let b = self.b as f64 / 255.0;
        let k = 1.0 - r.max(g).max(b);
        if k >= 0.999 { return "cmyk(0%, 0%, 0%, 100%)".into(); }
        let c = (1.0 - r - k) / (1.0 - k); let m = (1.0 - g - k) / (1.0 - k); let y = (1.0 - b - k) / (1.0 - k);
        format!("cmyk({:.0}%, {:.0}%, {:.0}%, {:.0}%)", c*100.0, m*100.0, y*100.0, k*100.0)
    }
    fn hsl(self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0; let g = self.g as f64 / 255.0; let b = self.b as f64 / 255.0;
        let max = r.max(g).max(b); let min = r.min(g).min(b); let l = (max + min) / 2.0;
        if (max-min).abs() < 0.0001 { return (0.0, 0.0, l); }
        let d = max - min; let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        let mut h = if max == r { (g-b)/d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b-r)/d + 2.0 } else { (r-g)/d + 4.0 };
        h *= 60.0; (h, s, l)
    }
    fn hsv(self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0; let g = self.g as f64 / 255.0; let b = self.b as f64 / 255.0;
        let max = r.max(g).max(b); let min = r.min(g).min(b); let d = max-min;
        let h = self.hsl().0; let s = if max == 0.0 { 0.0 } else { d / max }; (h, s, max)
    }
}

struct App { doc: Document, color: Color, hue: f64, sat: f64, val: f64, seeds: Vec<Color> }

thread_local! { static APP: std::cell::RefCell<Option<App>> = const { std::cell::RefCell::new(None) }; }

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let doc = web_sys::window().unwrap().document().unwrap();
    APP.with(|a| *a.borrow_mut() = Some(App { doc: doc.clone(), color: Color { r: 149, g: 152, b: 253, a: 1.0 }, hue:238.0, sat:0.411, val:0.992, seeds: vec![] }));
    draw_all(); render(); bind_canvas("spectrum", true); bind_canvas("value", false); bind_photo_canvas(); bind_buttons(); bind_inputs(); bind_opacity(); bind_image_import(); generate_palette(); Ok(())
}

fn bind_canvas(id: &str, is_spectrum: bool) {
    let canvas: HtmlCanvasElement = el(id).dyn_into().unwrap();
    let closure = Closure::<dyn FnMut(_)>::wrap(Box::new(move |e: PointerEvent| { e.prevent_default(); pick_from_event(&e, is_spectrum); }) as Box<dyn FnMut(_)>);
    canvas.add_event_listener_with_callback("pointerdown", closure.as_ref().unchecked_ref()).unwrap();
    canvas.add_event_listener_with_callback("pointermove", closure.as_ref().unchecked_ref()).unwrap(); closure.forget();
}
fn pick_from_event(e: &PointerEvent, spectrum: bool) { if e.buttons() == 0 && e.type_() == "pointermove" { return; } APP.with(|app| { let mut a=app.borrow_mut(); let a=a.as_mut().unwrap(); let canvas: HtmlCanvasElement = e.target().unwrap().dyn_into().unwrap(); let rect=canvas.get_bounding_client_rect(); let x=((e.client_x() as f64-rect.left())/rect.width()).clamp(0.0,1.0); let y=((e.client_y() as f64-rect.top())/rect.height()).clamp(0.0,1.0); if spectrum { a.hue=x*360.0; a.sat=1.0-y; } else { a.val=x; } let alpha=a.color.a; a.color=hsv_to_rgb(a.hue,a.sat,a.val); a.color.a=alpha; }); draw_all(); render(); }

fn draw_all() { APP.with(|app| { let a=app.borrow(); let a=a.as_ref().unwrap(); let spectrum: HtmlCanvasElement=el("spectrum").dyn_into().unwrap(); let sctx=ctx(&spectrum); let w=spectrum.width() as f64; let h=spectrum.height() as f64; let grad=sctx.create_linear_gradient(0.0,0.0,w,0.0); for i in 0..=12 { let hue=i as f64*30.0; grad.add_color_stop(i as f32/12.0, &hsv_to_rgb(hue,1.0,a.val).hex()).unwrap(); } sctx.set_fill_style(&grad); sctx.fill_rect(0.0,0.0,w,h); let white=sctx.create_linear_gradient(0.0,h,0.0,0.0); white.add_color_stop(0.0,"#fff").unwrap(); white.add_color_stop(1.0,"rgba(255,255,255,0)").unwrap(); sctx.set_fill_style(&white); sctx.fill_rect(0.0,0.0,w,h); marker(&sctx, a.hue/360.0*w, (1.0-a.sat)*h); let value: HtmlCanvasElement=el("value").dyn_into().unwrap(); let vctx=ctx(&value); let vg=vctx.create_linear_gradient(0.0,0.0,value.width() as f64,0.0); vg.add_color_stop(0.0,"#000").unwrap(); vg.add_color_stop(1.0,&hsv_to_rgb(a.hue,a.sat,1.0).hex()).unwrap(); vctx.set_fill_style(&vg); vctx.fill_rect(0.0,0.0,value.width() as f64,value.height() as f64); marker(&vctx, a.val*value.width() as f64, value.height() as f64/2.0); }); }
fn marker(ctx:&CanvasRenderingContext2d,x:f64,y:f64){
    ctx.set_stroke_style(&JsValue::from_str("#eaeaea"));
    ctx.set_line_width(1.0);
    ctx.stroke_rect(x-6.0,y-6.0,12.0,12.0);
    ctx.begin_path();
    ctx.move_to(x-10.0,y);
    ctx.line_to(x-3.0,y);
    ctx.move_to(x+3.0,y);
    ctx.line_to(x+10.0,y);
    ctx.move_to(x,y-10.0);
    ctx.line_to(x,y-3.0);
    ctx.move_to(x,y+3.0);
    ctx.line_to(x,y+10.0);
    ctx.stroke();
}

fn render(){ APP.with(|app| { let a=app.borrow(); let a=a.as_ref().unwrap(); set_text("swatch-name", &a.color.hex()); el("big-swatch").dyn_into::<HtmlElement>().unwrap().style().set_property("background", &a.color.rgba()).unwrap(); let (h,s,l)=a.color.hsl(); let (hh,ss,v)=a.color.hsv(); let rows=[("HEX",a.color.hex()),("HEX8",a.color.hex8()),("RGB",a.color.rgb()),("RGBA",a.color.rgba()),("HSL",format!("hsl({:.0}, {:.0}%, {:.0}%)",h,s*100.0,l*100.0)),("HSLA",format!("hsla({:.0}, {:.0}%, {:.0}%, {:.2})",h,s*100.0,l*100.0,a.color.a)),("HSV",format!("hsv({:.0}, {:.0}%, {:.0}%)",hh,ss*100.0,v*100.0)),("CMYK",a.color.cmyk())]; let html=rows.iter().map(|(k,v)| format!("<div class='code-row'><b>{}</b><code>{}</code><button data-copy='{}'>Copy</button></div>",k,v,v)).collect::<String>(); el("formats").set_inner_html(&html); set_text("opacity-value", &format!("{:.0}%", a.color.a*100.0)); let opacity=el("opacity-input").dyn_into::<HtmlInputElement>().unwrap(); opacity.set_value(&format!("{:.0}", a.color.a*100.0)); opacity.style().set_property("background", &format!("linear-gradient(90deg, var(--fg) 0%, var(--fg) {:.0}%, var(--bg) {:.0}%, var(--bg) 100%)", a.color.a*100.0, a.color.a*100.0)).unwrap(); bind_copy_buttons(); }); }
fn bind_copy_buttons(){ let buttons=web_sys::window().unwrap().document().unwrap().query_selector_all("[data-copy]").unwrap(); for i in 0..buttons.length(){ let b=buttons.item(i).unwrap(); let val=b.dyn_ref::<HtmlElement>().unwrap().get_attribute("data-copy").unwrap(); let cb=Closure::<dyn FnMut()>::wrap(Box::new(move || { let _=web_sys::window().unwrap().navigator().clipboard().write_text(&val); }) as Box<dyn FnMut()>); b.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref()).unwrap(); cb.forget(); }}

fn bind_buttons(){ for (id, action) in [("pin-color",0),("clear-seeds",1),("generate-palette",2)] { let cb=Closure::<dyn FnMut()>::wrap(Box::new(move || { APP.with(|app| { let mut a=app.borrow_mut(); let a=a.as_mut().unwrap(); match action {0=>a.seeds.push(a.color),1=>a.seeds.clear(),_=>{}} }); render_seeds(); generate_palette(); }) as Box<dyn FnMut()>); el(id).add_event_listener_with_callback("click", cb.as_ref().unchecked_ref()).unwrap(); cb.forget(); }}
fn render_seeds(){ APP.with(|app| { let a=app.borrow(); let a=a.as_ref().unwrap(); el("seeds").set_inner_html(&a.seeds.iter().map(|c| format!("<div class='chip' style='background:{}'>{}</div>",c.rgba(),c.hex())).collect::<String>()); }); }
fn generate_palette(){ APP.with(|app| { let a=app.borrow(); let a=a.as_ref().unwrap(); let seeds=if a.seeds.is_empty(){vec![a.color]}else{a.seeds.clone()}; let mut out=String::new(); for seed in seeds.iter().take(4){ let (h,s,v)=seed.hsv(); for off in [-18.0,-9.0,0.0,9.0,18.0] { let c=hsv_to_rgb((h+off+360.0)%360.0,(s*0.9+0.08).min(1.0),(v*0.92+0.06).min(1.0)); out.push_str(&format!("<div class='chip' style='background:{}'>{}</div>",c.rgba(),c.hex())); }} el("palette").set_inner_html(&out); }); }


fn bind_opacity(){ let cb=Closure::<dyn FnMut(Event)>::wrap(Box::new(move |_| { let val=el("opacity-input").dyn_into::<HtmlInputElement>().unwrap().value_as_number(); APP.with(|app| { let mut a=app.borrow_mut(); let a=a.as_mut().unwrap(); a.color.a=(val/100.0).clamp(0.0,1.0); }); render(); render_seeds(); generate_palette(); }) as Box<dyn FnMut(Event)>); el("opacity-input").add_event_listener_with_callback("input", cb.as_ref().unchecked_ref()).unwrap(); cb.forget(); }
fn bind_image_import(){ let cb=Closure::<dyn FnMut(Event)>::wrap(Box::new(move |_| { let input=el("image-input").dyn_into::<HtmlInputElement>().unwrap(); let Some(files)=input.files() else { return; }; let Some(file)=files.item(0) else { return; }; let reader=FileReader::new().unwrap(); let r=reader.clone(); let onload=Closure::<dyn FnMut(Event)>::wrap(Box::new(move |_| { let Some(url)=r.result().ok().and_then(|v|v.as_string()) else { return; }; let img=HtmlImageElement::new().unwrap(); let img_for_load=img.clone(); let load=Closure::<dyn FnMut()>::wrap(Box::new(move || { let canvas: HtmlCanvasElement=el("photo-canvas").dyn_into().unwrap(); canvas.set_width(960); canvas.set_height(430); let c=read_ctx(&canvas); c.clear_rect(0.0,0.0,960.0,430.0); let iw=img_for_load.width() as f64; let ih=img_for_load.height() as f64; let scale=(960.0/iw).min(430.0/ih); let dw=iw*scale; let dh=ih*scale; let dx=(960.0-dw)/2.0; let dy=(430.0-dh)/2.0; c.draw_image_with_html_image_element_and_dw_and_dh(&img_for_load,dx,dy,dw,dh).unwrap(); el("photo-panel").dyn_into::<HtmlElement>().unwrap().style().set_property("display","grid").unwrap(); set_text("photo-status","drag image to pick a pixel"); }) as Box<dyn FnMut()>); img.set_onload(Some(load.as_ref().unchecked_ref())); load.forget(); img.set_src(&url); }) as Box<dyn FnMut(Event)>); reader.set_onload(Some(onload.as_ref().unchecked_ref())); onload.forget(); reader.read_as_data_url(&file).unwrap(); }) as Box<dyn FnMut(Event)>); el("image-input").add_event_listener_with_callback("change", cb.as_ref().unchecked_ref()).unwrap(); cb.forget(); }
fn bind_photo_canvas(){ let cb=Closure::<dyn FnMut(PointerEvent)>::wrap(Box::new(move |e:PointerEvent| { if e.buttons() == 0 && e.type_() == "pointermove" { return; } e.prevent_default(); let canvas: HtmlCanvasElement=el("photo-canvas").dyn_into().unwrap(); let rect=canvas.get_bounding_client_rect(); let x=((e.client_x() as f64-rect.left())/rect.width()*canvas.width() as f64).clamp(0.0,canvas.width() as f64-1.0) as u32; let y=((e.client_y() as f64-rect.top())/rect.height()*canvas.height() as f64).clamp(0.0,canvas.height() as f64-1.0) as u32; let data=read_ctx(&canvas).get_image_data(x as f64,y as f64,1.0,1.0).unwrap().data().0; if data.len()<3 {return;} let c=Color{r:data[0],g:data[1],b:data[2],a:APP.with(|app| app.borrow().as_ref().unwrap().color.a)}; APP.with(|app| { let mut a=app.borrow_mut(); let a=a.as_mut().unwrap(); let (h,s,v)=c.hsv(); a.color=c; a.hue=h; a.sat=s; a.val=v; }); set_text("photo-status","picked pixel color"); draw_all(); render(); generate_palette(); }) as Box<dyn FnMut(PointerEvent)>); let canvas=el("photo-canvas"); canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref()).unwrap(); canvas.add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref()).unwrap(); cb.forget(); }

fn bind_inputs(){ for id in ["hex-input","rgb-input","hsl-input","hsv-input"] { let id_s=id.to_string(); let cb=Closure::<dyn FnMut(web_sys::Event)>::wrap(Box::new(move |_| { let val=el(&id_s).dyn_into::<HtmlInputElement>().unwrap().value(); if let Some(c)=parse_color(&id_s,&val){ APP.with(|app| { let mut a=app.borrow_mut(); let a=a.as_mut().unwrap(); let (h,s,v)=c.hsv(); let alpha=a.color.a; a.color=c; a.color.a=alpha; a.hue=h; a.sat=s; a.val=v; }); set_text("input-status","Loaded color."); draw_all(); render(); generate_palette(); }}) as Box<dyn FnMut(web_sys::Event)>); el(id).add_event_listener_with_callback("change", cb.as_ref().unchecked_ref()).unwrap(); cb.forget(); }}
fn parse_color(id:&str,v:&str)->Option<Color>{ let nums:Vec<f64>=v.replace(['#','%',',','(',')']," ").split_whitespace().filter_map(|x|x.parse().ok()).collect(); if id.contains("hex") { let s=v.trim().trim_start_matches('#'); return if s.len()==6 { Some(Color{r:u8::from_str_radix(&s[0..2],16).ok()?,g:u8::from_str_radix(&s[2..4],16).ok()?,b:u8::from_str_radix(&s[4..6],16).ok()?,a:1.0}) } else {None}; } if id.contains("rgb") && nums.len()>=3 { return Some(Color{r:nums[0].clamp(0.0,255.0) as u8,g:nums[1].clamp(0.0,255.0) as u8,b:nums[2].clamp(0.0,255.0) as u8,a:1.0}); } if id.contains("hsl") && nums.len()>=3 { return Some(hsl_to_rgb(nums[0], nums[1]/100.0, nums[2]/100.0)); } if id.contains("hsv") && nums.len()>=3 { return Some(hsv_to_rgb(nums[0],nums[1]/100.0,nums[2]/100.0)); } None }
fn hsl_to_rgb(h:f64,s:f64,l:f64)->Color{ let c=(1.0-(2.0*l-1.0).abs())*s; let x=c*(1.0-((h/60.0)%2.0-1.0).abs()); let m=l-c/2.0; let (r,g,b)=match (h%360.0+360.0)%360.0 { h if h<60.0=>(c,x,0.0), h if h<120.0=>(x,c,0.0), h if h<180.0=>(0.0,c,x), h if h<240.0=>(0.0,x,c), h if h<300.0=>(x,0.0,c), _=>(c,0.0,x)}; Color{r:((r+m)*255.0).round() as u8,g:((g+m)*255.0).round() as u8,b:((b+m)*255.0).round() as u8,a:1.0}}
fn hsv_to_rgb(h:f64,s:f64,v:f64)->Color{ let h=(h%360.0+360.0)%360.0; let s=s.clamp(0.0,1.0); let v=v.clamp(0.0,1.0); let c=v*s; let x=c*(1.0-((h/60.0)%2.0-1.0).abs()); let m=v-c; let (r,g,b)=match h { h if h<60.0=>(c,x,0.0), h if h<120.0=>(x,c,0.0), h if h<180.0=>(0.0,c,x), h if h<240.0=>(0.0,x,c), h if h<300.0=>(x,0.0,c), _=>(c,0.0,x)}; Color{r:((r+m)*255.0).round() as u8,g:((g+m)*255.0).round() as u8,b:((b+m)*255.0).round() as u8,a:1.0}}
fn el(id:&str)->web_sys::Element{ web_sys::window().unwrap().document().unwrap().get_element_by_id(id).unwrap() }
fn set_text(id:&str,t:&str){ el(id).set_text_content(Some(t)); }
fn ctx(c:&HtmlCanvasElement)->CanvasRenderingContext2d{ c.get_context("2d").unwrap().unwrap().dyn_into().unwrap() }
fn read_ctx(c:&HtmlCanvasElement)->CanvasRenderingContext2d{ let opts=js_sys::Object::new(); js_sys::Reflect::set(&opts, &JsValue::from_str("willReadFrequently"), &JsValue::TRUE).unwrap(); c.get_context_with_context_options("2d", &opts).unwrap().unwrap().dyn_into().unwrap() }
