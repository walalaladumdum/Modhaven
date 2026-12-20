// 3D-Skin-Vorschau.
import { SkinViewer } from "./types";

export function createSkinViewer(canvas:HTMLCanvasElement,opts?:{still?:boolean;yaw?:number}):SkinViewer{
  type V3=[number,number,number];
  type Face={p:[V3,V3,V3];tex:"skin"|"cape";r:[number,number,number,number];shade:number};
  const ctx=canvas.getContext("2d");
  let skin:HTMLImageElement|null=null,cape:HTMLImageElement|null=null,slim=false,yaw=opts?.yaw??-0.6,dragging=false,lastX=0,running=false;
  const load=(url:string)=>new Promise<HTMLImageElement|null>(resolve=>{
    if(!url){resolve(null);return;}
    const src=url.replace(/^http:\/\//i,"https://");
    const attempt=(n:number)=>{const img=new Image();img.onload=()=>resolve(img);img.onerror=()=>{if(n>=3)resolve(null);else window.setTimeout(()=>attempt(n+1),600*n);};img.src=src;};
    attempt(1);
  });
  const box=(tex:"skin"|"cape",u:number,v:number,w:number,h:number,d:number,min:V3,grow:number,swap:boolean):Face[]=>{
    const x0=min[0]-grow,y0=min[1]-grow,z0=min[2]-grow,x1=min[0]+w+grow,y1=min[1]+h+grow,z1=min[2]+d+grow;
    const front:[number,number,number,number]=[u+d,v+d,w,h],back:[number,number,number,number]=[u+2*d+w,v+d,w,h];
    return [
      {p:[[x0,y1,z1],[x1,y1,z1],[x0,y0,z1]],tex,r:swap?back:front,shade:1},
      {p:[[x1,y1,z0],[x0,y1,z0],[x1,y0,z0]],tex,r:swap?front:back,shade:.8},
      {p:[[x0,y1,z0],[x0,y1,z1],[x0,y0,z0]],tex,r:[u,v+d,d,h],shade:.7},
      {p:[[x1,y1,z1],[x1,y1,z0],[x1,y0,z1]],tex,r:[u+d+w,v+d,d,h],shade:.7},
      {p:[[x0,y1,z0],[x1,y1,z0],[x0,y1,z1]],tex,r:[u+d,v,w,d],shade:1.1},
      {p:[[x0,y0,z1],[x1,y0,z1],[x0,y0,z0]],tex,r:[u+d+w,v,w,d],shade:.6}
    ];
  };
  const swing=(faces:Face[],py:number,angle:number,pz=0):Face[]=>{
    const c=Math.cos(angle),s=Math.sin(angle);
    return faces.map(f=>({...f,p:f.p.map(([x,y,z])=>{const dy=y-py,dz=z-pz;return [x,py+dy*c-dz*s,pz+dy*s+dz*c] as V3;}) as [V3,V3,V3]}));
  };
  const build=(t:number):Face[]=>{
    if(!skin)return [];
    const legacy=skin.height*2===skin.width;const arm=slim?3:4;const f:Face[]=[];
    const a=opts?.still?0:Math.sin(t*2.6)*.65;
    f.push(...box("skin",0,0,8,8,8,[-4,24,-4],0,false),...box("skin",32,0,8,8,8,[-4,24,-4],.5,false));
    f.push(...box("skin",16,16,8,12,4,[-4,12,-2],0,false));
    const rightArm=[...box("skin",40,16,arm,12,4,[-4-arm,12,-2],0,false),...(legacy?[]:box("skin",40,32,arm,12,4,[-4-arm,12,-2],.25,false))];
    const leftArm=[...box("skin",legacy?40:32,legacy?16:48,arm,12,4,[4,12,-2],0,false),...(legacy?[]:box("skin",48,48,arm,12,4,[4,12,-2],.25,false))];
    const rightLeg=[...box("skin",0,16,4,12,4,[-4,0,-2],0,false),...(legacy?[]:box("skin",0,32,4,12,4,[-4,0,-2],.25,false))];
    const leftLeg=[...box("skin",legacy?0:16,legacy?16:48,4,12,4,[0,0,-2],0,false),...(legacy?[]:box("skin",0,48,4,12,4,[0,0,-2],.25,false))];
    f.push(...swing(rightArm,24,a),...swing(leftArm,24,-a),...swing(rightLeg,12,-a),...swing(leftLeg,12,a));
    if(!legacy)f.push(...box("skin",16,32,8,12,4,[-4,12,-2],.25,false));
    if(cape)f.push(...swing(box("cape",0,0,10,16,1,[-5,8,-3.2],0,true),24,.1+(Math.sin(t*2.6+1)+1)*.12,-3.2));
    return f;
  };
  const draw=()=>{
    if(!ctx)return;
    const w=canvas.width,h=canvas.height;
    ctx.setTransform(1,0,0,1,0,0);ctx.filter="none";ctx.clearRect(0,0,w,h);ctx.imageSmoothingEnabled=false;
    if(!skin)return;
    const s=h/38,cy=Math.cos(yaw),sy=Math.sin(yaw),pitch=.2,cp=Math.cos(pitch),sp=Math.sin(pitch);
    const proj=(p:V3):V3=>{const x=p[0]*cy+p[2]*sy,z=-p[0]*sy+p[2]*cy,y=p[1]-16;return [w/2+x*s,h/2-(y*cp-z*sp)*s,y*sp+z*cp];};
    const visible:{f:Face;a:V3;b:V3;c:V3;depth:number}[]=[];
    for(const f of build(performance.now()/1000)){
      const a=proj(f.p[0]),b=proj(f.p[1]),c=proj(f.p[2]);
      if((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])<=0)continue;
      visible.push({f,a,b,c,depth:(b[2]+c[2])/2});
    }
    visible.sort((m,n)=>m.depth-n.depth);
    for(const {f,a,b,c} of visible){
      const img=f.tex==="skin"?skin:cape;if(!img)continue;
      const k=img.width/64,rx=f.r[0]*k,ry=f.r[1]*k,rw=f.r[2]*k,rh=f.r[3]*k;
      const m=(b[0]-a[0])/rw,n=(b[1]-a[1])/rw,o=(c[0]-a[0])/rh,q=(c[1]-a[1])/rh;
      ctx.setTransform(m,n,o,q,a[0]-m*rx-o*ry,a[1]-n*rx-q*ry);
      ctx.filter=f.shade===1?"none":`brightness(${f.shade})`;
      ctx.drawImage(img,rx,ry,rw,rh,rx,ry,rw,rh);
    }
    ctx.setTransform(1,0,0,1,0,0);ctx.filter="none";
  };
  const loop=()=>{
    if(!canvas.isConnected){running=false;return;}
    if(!canvas.hidden)draw();
    requestAnimationFrame(loop);
  };
  const start=()=>{if(opts?.still){draw();return;}if(!running){running=true;requestAnimationFrame(loop);}};
  canvas.addEventListener("pointerdown",event=>{dragging=true;lastX=event.clientX;canvas.setPointerCapture(event.pointerId);canvas.style.cursor="grabbing";});
  canvas.addEventListener("pointermove",event=>{if(!dragging)return;yaw+=(event.clientX-lastX)*.015;lastX=event.clientX;});
  const stop=()=>{dragging=false;canvas.style.cursor="grab";};
  canvas.addEventListener("pointerup",stop);canvas.addEventListener("pointercancel",stop);
  return {
    setSkin:(url,isSlim)=>{slim=isSlim;void load(url).then(img=>{
      const empty=opts?.still?null:document.querySelector<HTMLElement>("#cosmetics-skin-empty");
      if(img){skin=img;canvas.hidden=false;if(empty)empty.hidden=true;start();}
      else if(!skin){canvas.hidden=true;if(empty){empty.hidden=false;empty.textContent="Das Skin-Bild konnte nicht geladen werden. Mit „Aktualisieren“ versuchst du es erneut.";}}
    });},
    setSlim:isSlim=>{slim=isSlim;},
    setCape:url=>{void load(url).then(img=>{cape=img;})}
  };
}

/** Erkennt am Skin-Bild, ob es das schmale Alex-Modell ist (nur bei 64×64: der Armstreifen ist leer). */
export function detectSlim(dataUrl:string):Promise<boolean|null>{
  return new Promise(resolve=>{
    const img=new Image();
    img.onload=()=>{
      if(img.width!==64||img.height!==64){resolve(img.height===32?false:null);return;}
      const canvas=document.createElement("canvas");canvas.width=64;canvas.height=64;
      const ctx=canvas.getContext("2d");if(!ctx){resolve(null);return;}
      ctx.drawImage(img,0,0);
      try{const data=ctx.getImageData(54,20,2,12).data;let transparent=true;for(let i=3;i<data.length;i+=4)if(data[i]!==0){transparent=false;break;}resolve(transparent);}
      catch{resolve(null);}
    };
    img.onerror=()=>resolve(null);
    img.src=dataUrl;
  });
}

export function drawCapeThumb(canvas:HTMLCanvasElement,url:string){
  const ctx=canvas.getContext("2d");if(!ctx||!url)return;
  const img=new Image();
  img.onload=()=>{const k=img.width/64;ctx.imageSmoothingEnabled=false;ctx.clearRect(0,0,canvas.width,canvas.height);ctx.drawImage(img,1*k,1*k,10*k,16*k,0,0,canvas.width,canvas.height);};
  img.src=url.replace(/^http:\/\//i,"https://");
}
