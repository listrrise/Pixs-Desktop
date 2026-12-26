#include <stdio.h>
#include <assert.h>
#include <stdlib.h>
#include <stdint.h>
extern int pixs_gl_ready(void);
extern int pixs_gl_draw(const float*,int,int,const float*,int,uint8_t*);
int main(void){
    if(!pixs_gl_ready()){fprintf(stderr,"No GL context\n");return 2;}
    const float vertices[]={
        -.5,-.5,.4, 0,0,1, 1,0,0,0,
         .5,-.5,.4, 0,0,1, 1,0,0,0,
          0, .5,.4, 0,0,1, 1,0,0,0,
        -.6,-.6,0, 0,0,1, 0,1,0,0,
         .6,-.6,0, 0,0,1, 0,1,0,0,
          0, .6,0, 0,0,1, 0,1,0,0};
    float poses[]={0,0,0,0,0,1,0,0,1,0,0,1, 0,0,0,0,0,1,.4,0,.5,0,0,1};
    uint8_t bytes[320*320*4];
    for(int i=0;i<50;i++){
        int side=i%3==0?64:i%3==1?320:112;
        assert(pixs_gl_draw(i?NULL:vertices,i?0:6,side,poses,1,bytes));
        int k=(side*side/2+side/2)*4;
        assert(bytes[k]==0 && bytes[k+1]==0 && bytes[k+2]==255 && bytes[k+3]==255);
        assert(!bytes[3] && !bytes[side*side*4-1]);
        poses[8]=.5;
        assert(pixs_gl_draw(NULL,0,side,poses,2,bytes));
        assert(bytes[k+3]>120 && bytes[k+3]<135);
        poses[8]=1;
    }
    puts("GL readback: 100 frames, BGRA, transparent corners, depth, cache, resizing and exposure passed");
}
