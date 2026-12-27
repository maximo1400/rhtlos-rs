#include <algorithm>
#include <cmath>
using namespace std;
// depth, face and the two corner weights at every pixel centre
extern "C" void gbuf(int w,int n,const float*p,const int*f,float*depth,int*face,float*bary){
 for(int i=0;i<n;i++){
  auto A=p+3*f[3*i],B=p+3*f[3*i+1],C=p+3*f[3*i+2];
  float u=B[0]-A[0],v=B[1]-A[1],a=C[0]-A[0],b=C[1]-A[1],den=u*b-v*a;if(fabs(den)<1e-5)continue;
  int x0=max(0,(int)min({A[0],B[0],C[0]})),x1=min(w-1,(int)max({A[0],B[0],C[0]}));
  int y0=max(0,(int)min({A[1],B[1],C[1]})),y1=min(w-1,(int)max({A[1],B[1],C[1]}));
  for(int y=y0;y<=y1;y++)for(int x=x0;x<=x1;x++){
   float dx=x+.5f-A[0],dy=y+.5f-A[1],l=(dx*b-dy*a)/den,m=(dy*u-dx*v)/den;
   if(l<-1e-5||m<-1e-5||l+m>1.00001f)continue;
   int j=y*w+x;float z=A[2]+l*(B[2]-A[2])+m*(C[2]-A[2]);
   if(z>depth[j]){depth[j]=z;face[j]=i;bary[2*j]=l;bary[2*j+1]=m;}
  }}}
