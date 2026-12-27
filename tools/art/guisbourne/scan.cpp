#include <algorithm>
#include <cmath>
#include <vector>
using namespace std;
extern "C" void draw(int w,int n,float *p,int *f,float *c,unsigned char *out){
 int s=w*2;
 vector<float> depth(s*s,-10000);vector<int> face(s*s,-1);
 for(int i=0;i<n;i++){
  auto A=p+3*f[3*i],B=p+3*f[3*i+1],C=p+3*f[3*i+2];
  float u=B[0]-A[0],v=B[1]-A[1],a=C[0]-A[0],b=C[1]-A[1],den=u*b-v*a;
  if(abs(den)<.00001)continue;
  int x0=max(0,int(min({A[0],B[0],C[0]}))),x1=min(s-1,int(max({A[0],B[0],C[0]})));
  int y0=max(0,int(min({A[1],B[1],C[1]}))),y1=min(s-1,int(max({A[1],B[1],C[1]})));
  for(int y=y0;y<=y1;y++)for(int x=x0;x<=x1;x++){
   float dx=x+.5-A[0],dy=y+.5-A[1],l=(dx*b-dy*a)/den,m=(dy*u-dx*v)/den;
   if(l<-.00001||m<-.00001||l+m>1.00001)continue;
   int j=y*s+x;float z=A[2]+l*(B[2]-A[2])+m*(C[2]-A[2]);
   if(z>depth[j])depth[j]=z,face[j]=i;
  }
 }
 for(int y=1;y<w-1;y++)for(int x=1;x<w-1;x++){
  int k=2*y*s+2*x;
  if(face[k]<0&&face[k+1]<0&&face[k+s]<0&&face[k+s+1]<0)continue;
  float rgb[3]={};int count=0;
  for(int j:{k,k+1,k+s,k+s+1}){
   if(face[j]<0)continue;
   float shade=1;
   for(int o:{2,-2,2*s,-2*s}){
    if(depth[j]-depth[j+o]>3.6)shade=min(shade,.25f);
    if(depth[j+o]-depth[j]>3)shade=min(shade,.53f);
   }
   for(int h=0;h<3;h++)rgb[h]+=c[3*face[j]+h]*shade;
   count++;
  }
  auto q=out+4*(y*w+x);q[3]=(255*count+2)/4;for(int h=0;h<3;h++)q[h]=min(255.f,rgb[h]/count);
 }
}
