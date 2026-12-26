// Private offscreen OpenGL ES 3 renderer. The GTK thread owns all resources.
// Use the EGL and GLES runtime ABI so dev headers and Cargo downloads aren't needed.
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
typedef void *Handle;
typedef unsigned int U;
typedef unsigned char Byte;
typedef int I;
extern Handle eglGetDisplay(Handle),eglGetCurrentDisplay(void),eglGetCurrentContext(void),eglGetCurrentSurface(I);
typedef void (*EglFunc)(void);
extern EglFunc eglGetProcAddress(const char*);
extern U eglInitialize(Handle,I*,I*),eglBindAPI(U),eglQueryAPI(void),eglChooseConfig(Handle,const I*,Handle*,I,I*);
extern Handle eglCreateContext(Handle,Handle,Handle,const I*),eglCreatePbufferSurface(Handle,Handle,const I*);
extern U eglMakeCurrent(Handle,Handle,Handle,Handle),eglDestroySurface(Handle,Handle),eglDestroyContext(Handle,Handle);
extern const Byte *glGetString(U);
extern U glGetError(void),glCreateShader(U),glCreateProgram(void),glCheckFramebufferStatus(U);
extern I glGetUniformLocation(U,const char*);
extern void glShaderSource(U,I,const char *const*,const I*),glCompileShader(U),glGetShaderiv(U,U,I*),glGetShaderInfoLog(U,I,I*,char*),
 glAttachShader(U,U),glLinkProgram(U),glGetProgramiv(U,U,I*),glGetProgramInfoLog(U,I,I*,char*),glDeleteShader(U),glUseProgram(U),
 glGenFramebuffers(I,U*),glBindFramebuffer(U,U),glFramebufferTexture2D(U,U,U,U,I),glFramebufferRenderbuffer(U,U,U,U),
 glGenRenderbuffers(I,U*),glBindRenderbuffer(U,U),glRenderbufferStorage(U,U,I,I),glGenTextures(I,U*),glBindTexture(U,U),
 glTexParameteri(U,U,I),glTexImage2D(U,I,I,I,I,I,U,U,const void*),
 glViewport(I,I,I,I),glScissor(I,I,I,I),glClearColor(float,float,float,float),glClear(U),
 glGenBuffers(I,U*),glBindBuffer(U,U),glBufferData(U,ptrdiff_t,const void*,U),glEnableVertexAttribArray(U),
 glVertexAttribPointer(U,I,U,Byte,I,const void*),glDrawArrays(U,I,I),glEnable(U),glDisable(U),glBlendFunc(U,U),
 glUniform1f(I,float),glUniform2f(I,float,float),glUniform3f(I,float,float,float),glReadPixels(I,I,I,I,U,U,void*);
enum {FB=0x8D40,RB=0x8D41,TEX=0x0DE1,RGBA=0x1908,RGBA8=0x8058,UBYTE=0x1401,
      COLOR0=0x8CE0,DEPTH=0x0B71,BLEND=0x0BE2,ARRAY=0x8892,END=0x3038,ES=0x30A0};
typedef struct {Handle display,context,read,draw; U api;} Saved;
static Saved save(void){
    Saved s={eglGetCurrentDisplay(),eglGetCurrentContext(),eglGetCurrentSurface(0x305A),eglGetCurrentSurface(0x3059),eglQueryAPI()};
    return s;
}
typedef struct {
    Handle display,context,pbuffer;
    U model,resolve,fb[2],tex[2],depth,vbo;
    I eyes,angle,stretch,shift,zoom,weight,capacity,count;
    int state;
} Renderer;
static _Thread_local Renderer g;
static void restore(Saved s){
    if(g.display && eglGetCurrentContext()==g.context && g.context)
        eglMakeCurrent(g.display,NULL,NULL,NULL);
    eglBindAPI(s.api);
    if(s.context && eglGetCurrentContext()!=s.context)eglMakeCurrent(s.display,s.draw,s.read,s.context);
}
static U program(const char *vert,const char *frag){
    U p=glCreateProgram();I ok;char log[512]={0};
    for(I i=0;i<2;++i){
        U shader=glCreateShader(i?0x8B30:0x8B31);
        const char *src=i?frag:vert;
        glShaderSource(shader,1,&src,NULL);glCompileShader(shader);glGetShaderiv(shader,0x8B81,&ok);
        if(!ok){glGetShaderInfoLog(shader,sizeof(log),NULL,log);fprintf(stderr,"Pixs shader: %s\n",log);return 0;}
        glAttachShader(p,shader);glDeleteShader(shader);
    }
    glLinkProgram(p);glGetProgramiv(p,0x8B82,&ok);
    if(!ok){glGetProgramInfoLog(p,sizeof(log),NULL,log);fprintf(stderr,"Pixs link: %s\n",log);return 0;}
    return p;
}
static const char *vs=
"#version 300 es\n"
"layout(location=0) in vec3 point; layout(location=1) in vec3 normal; layout(location=2) in vec4 material;\n"
"uniform vec3 eyes,angle;uniform vec2 stretch,shift;uniform float zoom;out vec3 N;out vec4 M;\n"
"vec3 rotate3(vec3 p){vec3 s=sin(angle),c=cos(angle);"
"p.xz=mat2(c.x,-s.x,s.x,c.x)*p.xz;p.yz=mat2(c.y,s.y,-s.y,c.y)*p.yz;"
"p.xy=mat2(c.z,s.z,-s.z,c.z)*p.xy;return p;}\n"
"void main(){vec3 pos=point;vec3 n=normal;M=material;"
"if(material.a<0.){bool art=material.a> -1.5;float blink=clamp(eyes.z,.06,1.);"
"if(art && blink<=.17){gl_Position=vec4(3.,3.,3.,1.);N=n;return;}"
"pos.x+=eyes.x*(art?.109:.064);pos.y=.03+(pos.y-.03)*blink-eyes.y*(.063+(art?.078*blink:0.));"
"n.y/=blink;M.a=art?0.:.07;}"
"vec3 v=rotate3(pos);N=rotate3(normalize(n));"
"vec2 d=vec2(v.x,-v.y);float a=length(stretch);if(a>0.0001){vec2 dir=stretch/a;"
"vec2 axis=dir*dot(dir,d);d=axis*(1.+a)+(d-axis)*inversesqrt(1.+a);}"
"float w=5.-v.z;gl_Position=vec4(d*zoom*5.+shift*w,-v.z,w);}";
static const char *fs=
"#version 300 es\nprecision highp float;in vec3 N;in vec4 M;out vec4 result;\n"
"void main(){vec3 n=normalize(N);vec3 col=M.rgb;if(M.a>0.){"
"float light=max(dot(n,vec3(-.49,.59,.64)),0.);"
"float shine=pow(max(dot(n,vec3(-.34,.42,.84)),0.),24.)*M.a;"
"float rim=pow(max(1.-n.z,0.),3.)*.22;"
"col=col*(.54+.60*light)+shine+rim*vec3(.53,.73,1.);}"
"result=vec4(col.bgr,1.);}";
static const char *resolve_vs=
"#version 300 es\nvoid main(){vec2 v=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(v*2.-1.,0.,1.);}";
static const char *resolve_fs=
"#version 300 es\nprecision highp float;uniform highp sampler2D frame;uniform float weight;out vec4 result;"
"void main(){ivec2 p=ivec2(gl_FragCoord.xy)*2;result=weight*.25*(texelFetch(frame,p,0)+"
"texelFetch(frame,p+ivec2(1,0),0)+texelFetch(frame,p+ivec2(0,1),0)+texelFetch(frame,p+ivec2(1),0));}";
static int context(Handle display){
    I count=0;Handle config=NULL;
    const I options[]={0x3033,1,0x3040,0x40,0x3024,8,0x3023,8,0x3022,8,END};
    const I tiny[]={0x3057,1,0x3056,1,END},version[]={0x3098,3,END};
    if(!display||!eglInitialize(display,NULL,NULL)||!eglChooseConfig(display,options,&config,1,&count)||!count)return 0;
    Handle ctx=eglCreateContext(display,config,NULL,version);
    if(!ctx)return 0;
    Handle pb=eglCreatePbufferSurface(display,config,tiny);
    if(!pb||!eglMakeCurrent(display,pb,pb,ctx)){
        if(pb)eglDestroySurface(display,pb);
        eglDestroyContext(display,ctx);return 0;
    }
    g.display=display;g.context=ctx;g.pbuffer=pb;
    return 1;
}
static void dispose(void){
    if(g.pbuffer)eglDestroySurface(g.display,g.pbuffer);
    if(g.context)eglDestroyContext(g.display,g.context);
    g.context=g.pbuffer=NULL;g.state=-1;
}
static int init(void){
    if(!eglBindAPI(ES))return 0;
    typedef Handle (*Platform)(U,void*,const I*);
    Platform platform=(Platform)eglGetProcAddress("eglGetPlatformDisplayEXT");
    if(!(platform && context(platform(0x31DD,NULL,NULL)))&&!context(eglGetDisplay(NULL)))return 0;
    const char *name=(const char*)glGetString(0x1F01);
    if(!name)return 0;
    const char *mode=getenv("PIXS_RENDERER");
    if((strstr(name,"llvmpipe")||strstr(name,"softpipe")||strstr(name,"Software Rasterizer")||strstr(name,"SwiftShader"))&&
        (!mode||strcmp(mode,"gl-test"))){
        fprintf(stderr,"Pixs: software GL (%s) skipped\n",name);return 0;
    }
    g.model=program(vs,fs);g.resolve=program(resolve_vs,resolve_fs);
    if(!g.model||!g.resolve)return 0;
    g.eyes=glGetUniformLocation(g.model,"eyes");
    g.angle=glGetUniformLocation(g.model,"angle");g.stretch=glGetUniformLocation(g.model,"stretch");
    g.zoom=glGetUniformLocation(g.model,"zoom");g.shift=glGetUniformLocation(g.model,"shift");
    g.weight=glGetUniformLocation(g.resolve,"weight");
    glGenTextures(2,g.tex);glGenFramebuffers(2,g.fb);glGenRenderbuffers(1,&g.depth);
    glGenBuffers(1,&g.vbo);glBindBuffer(ARRAY,g.vbo);
    for(U i=0;i<3;i++){
        glVertexAttribPointer(i,i==2?4:3,0x1406,0,40,(void*)(uintptr_t)(i*12));
        glEnableVertexAttribArray(i);
    }
    glBlendFunc(1,1);glClearColor(0,0,0,0);glEnable(0x0C11);glDisable(0x0BD0);
    if(glGetError())return 0;
    fprintf(stderr,"Pixs: OpenGL ES 3 — %s\n",name);return 1;
}
int pixs_gl_ready(void){
    if(!g.state){
        const char *mode=getenv("PIXS_RENDERER");
        if(mode&&!strcmp(mode,"cpu"))g.state=-1;
        else{
            Saved s=save();int ok=init();restore(s);
            if(!ok)dispose();else g.state=1;
        }
        if(g.state<0)fprintf(stderr,"Pixs: CPU renderer, single pass\n");
    }
    return g.state>0;
}
static int allocate(I side){
    if(side<=g.capacity)return 1;
    I cap=(side+63)&~63;
    for(I i=0;i<2;++i){
        I n=i?cap:cap*2;
        glBindTexture(TEX,g.tex[i]);
        glTexParameteri(TEX,0x2801,0x2600);glTexParameteri(TEX,0x2800,0x2600);
        glTexImage2D(TEX,0,RGBA8,n,n,0,RGBA,UBYTE,NULL);
        glBindFramebuffer(FB,g.fb[i]);glFramebufferTexture2D(FB,COLOR0,TEX,g.tex[i],0);
        if(!i){
            glBindRenderbuffer(RB,g.depth);glRenderbufferStorage(RB,0x81A6,n,n);
            glFramebufferRenderbuffer(FB,0x8D00,RB,g.depth);
        }
        if(glCheckFramebufferStatus(FB)!=0x8CD5)return 0;
    }
    g.capacity=cap;return 1;
}
static void target(I i,I n){
    glBindFramebuffer(FB,g.fb[i]);glViewport(0,0,n,n);glScissor(0,0,n,n);
}
// One VBO upload only on mesh changes. Each pose has 12 packed floats:
// yaw, pitch, roll, screen stretch xy, relative zoom, shift xy, weight, gaze xy, blink.
int pixs_gl_draw(const float *vertices,I count,I side,const float *poses,I samples,Byte *out){
    if(!pixs_gl_ready()||!out||!poses||side<2||side>1024||samples<1||samples>6)return 0;
    Saved s=save();
    if(!eglBindAPI(ES)||!eglMakeCurrent(g.display,g.pbuffer,g.pbuffer,g.context)||!allocate(side))goto fail;
    if(vertices && count>0){
        glBindBuffer(ARRAY,g.vbo);glBufferData(ARRAY,(ptrdiff_t)count*40,vertices,0x88E8);
        g.count=count;
    }
    if(!g.count)goto fail;
    target(1,side);glClear(0x4000);
    for(I i=0;i<samples;++i){
        const float *p=poses+i*12;
        target(0,side*2);
        glBindTexture(TEX,0);glDisable(BLEND);glEnable(DEPTH);glClear(0x4100);
        glUseProgram(g.model);glUniform3f(g.eyes,p[9],p[10],p[11]);glUniform3f(g.angle,p[0],p[1],p[2]);
        glUniform2f(g.stretch,p[3],p[4]);glUniform1f(g.zoom,p[5]);glUniform2f(g.shift,p[6],p[7]);
        glDrawArrays(4,0,g.count);
        target(1,side);glDisable(DEPTH);glEnable(BLEND);
        glUseProgram(g.resolve);glBindTexture(TEX,g.tex[0]);glUniform1f(g.weight,p[8]);glDrawArrays(4,0,3);
    }
    // Only the resolved, tightly bounded mascot crosses back to GTK3.
    glReadPixels(0,0,side,side,RGBA,UBYTE,out);
    if(glGetError())goto fail;
    restore(s);return 1;
fail:
    restore(s);dispose();fprintf(stderr,"Pixs: GL draw failed, switching to CPU\n");return 0;
}
