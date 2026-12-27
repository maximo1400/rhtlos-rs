#include <algorithm>
#include <cmath>
#include <cstring>
#include <vector>
using namespace std;
// Cost of nc candidate bodies against nd target views. P: nc*nd*nv*3 (x,y in half-pixels of a 110x110 picture, depth). tgt: nd*110*110*4, blurred premultiplied rgb/200 + alpha
extern "C" void cost(int nc,int nd,int nv,int nf,const float*P,const int*F,const float*col,const float*tgt,const float*area,float*out){
 const int W=220,H=110;vector<float> z(W*W),b(H*H*4),t(H*H*4);vector<int> f(W*W);
 vector<int> box(4*nd);
 for(int d=0;d<nd;d++){int*b=&box[4*d];b[0]=b[2]=H;b[1]=b[3]=0;for(int y=0;y<H;y++)for(int x=0;x<H;x++)if(tgt[4L*(H*H*d+y*H+x)+3]>0){b[0]=min(b[0],x);b[1]=max(b[1],x);b[2]=min(b[2],y);b[3]=max(b[3],y);}}
 for(int c=0;c<nc;c++)for(int d=0;d<nd;d++){
  const float*p=P+3L*nv*(c*nd+d);const float*g=tgt+4L*H*H*d;
  float lx=1e9,hx=-1e9,ly=1e9,hy=-1e9;for(int i=0;i<nv;i++){lx=min(lx,p[3*i]);hx=max(hx,p[3*i]);ly=min(ly,p[3*i+1]);hy=max(hy,p[3*i+1]);}
  const int*bx=box.data()+4*d;int X0=max(0,min(bx[0],(int)(lx/2)-2)),X1=min(H-1,max(bx[1],(int)(hx/2)+2)),Y0=max(0,min(bx[2],(int)(ly/2)-2)),Y1=min(H-1,max(bx[3],(int)(hy/2)+2));
  for(int y=2*Y0;y<=2*Y1+1;y++){fill(&z[y*W+2*X0],&z[y*W+2*X1+1]+1,-1e9f);fill(&f[y*W+2*X0],&f[y*W+2*X1+1]+1,-1);}
  for(int i=0;i<nf;i++){const float*A=p+3*F[3*i],*B=p+3*F[3*i+1],*C=p+3*F[3*i+2];
   float u=B[0]-A[0],v=B[1]-A[1],a=C[0]-A[0],e=C[1]-A[1],den=u*e-v*a;if(fabs(den)<1e-5)continue;
   int x0=max(0,(int)ceilf(min(A[0],min(B[0],C[0]))-.5f)),x1=min(W-1,(int)floorf(max(A[0],max(B[0],C[0]))-.5f)),y0=max(0,(int)ceilf(min(A[1],min(B[1],C[1]))-.5f)),y1=min(W-1,(int)floorf(max(A[1],max(B[1],C[1]))-.5f));if(x0>x1||y0>y1)continue;float iv=1/den;
   for(int y=y0;y<=y1;y++)for(int x=x0;x<=x1;x++){float dx=x+.5f-A[0],dy=y+.5f-A[1],l=(dx*e-dy*a)*iv,m=(dy*u-dx*v)*iv;if(l<0||m<0||l+m>1)continue;
    float q=A[2]+l*(B[2]-A[2])+m*(C[2]-A[2]);int j=y*W+x;if(q>z[j]){z[j]=q;f[j]=i;}}}
  for(int y=Y0;y<=Y1;y++)for(int x=X0;x<=X1;x++){float*q=&b[4*(y*H+x)];q[0]=q[1]=q[2]=q[3]=0;for(int k:{2*y*W+2*x,2*y*W+2*x+1,2*y*W+W+2*x,2*y*W+W+2*x+1})if(f[k]>=0){const float*e=col+3*f[k];q[0]+=e[0]/800;q[1]+=e[1]/800;q[2]+=e[2]/800;q[3]+=.25f;}}
  // 3x3 blur
  for(int y=Y0;y<=Y1;y++)for(int x=X0;x<=X1;x++)for(int h=0;h<4;h++)t[4*(y*H+x)+h]=(b[4*(y*H+max(x-1,X0))+h]+b[4*(y*H+x)+h]+b[4*(y*H+min(x+1,X1))+h])/3;
  float s=0;
  for(int y=Y0;y<=Y1;y++)for(int x=X0;x<=X1;x++){int j=4*(y*H+x),u=4*(max(y-1,Y0)*H+x),w=4*(min(y+1,Y1)*H+x);float n[4];for(int h=0;h<4;h++)n[h]=(t[u+h]+t[j+h]+t[w+h])/3;
   float a=n[3],e=g[j+3];if(a<=0&&e<=0)continue;float m=min(a,e),r=0;if(m>0){for(int h=0;h<3;h++){float k=n[h]/a-g[j+h]/e;r+=k*k;}r=min(1.f,sqrt(r));}s+=fabs(a-e)+m*r;}
  out[c*nd+d]=s/area[d];
 }}
