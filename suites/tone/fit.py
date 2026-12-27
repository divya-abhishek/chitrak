"""How the numbers of AgX in crates/chitrak-world/src/tone.wgsl were found.

python fit.py FOLDER

FOLDER/fit.json is made by make_reference.py with N = 6000 and seed 7, so the 512 colours
of reference.json, which the test uses, are not the ones that were fitted.
"""
import json,sys,numpy as np
S=sys.argv[1]
def load(p):
    d=json.load(open(p))['agx']; return np.array([a for a,_ in d]),np.array([b for _,b in d])
X,Y=load(S+'/fit.json'); XT,YT=load('suites/tone/reference.json')
K=20; lo,hi=-12.47393,4.026069
knots=np.linspace(0,1,K)
def mats(p):
    a=p.reshape(3,2); return np.array([[1-a[0,0]-a[0,1],a[0,0],a[0,1]],[a[1,0],1-a[1,0]-a[1,1],a[1,1]],[a[2,0],a[2,1],1-a[2,0]-a[2,1]]])
def spline(v,y):
    # Catmull-Rom on even knots
    t=np.clip(v,0,1)*(K-1); i=np.minimum(t.astype(int),K-2); f=t-i
    e=np.concatenate([[2*y[0]-y[1]],y,[2*y[-1]-y[-2]]]); a,b,c,d=e[i],e[i+1],e[i+2],e[i+3]
    return b+.5*f*(c-a+f*(2*a-5*b+4*c-d+f*(3*(b-c)+d-a)))
def enc(v): return np.where(v<=.0031308,v*12.92,1.055*np.maximum(v,1e-9)**(1/2.4)-.055)
G=float(sys.argv[2]) if len(sys.argv)>2 else 2.4
def f(p,x):
    v=np.maximum(x@mats(p[:6]).T,0); v=(np.log2(np.maximum(v,1e-10))-lo)/(hi-lo)
    v=spline(v,p[12:]); v=np.maximum(v,0)**G; v=v@mats(p[6:12]).T
    return enc(np.clip(v,0,1))
g=np.linspace(0,1,K)
p=np.concatenate([[.33*.3,.05,.1,.1,.1,.1],[-.1]*6,1/(1+np.exp(-(g-.6)*9))])
lam=1e-2; r=(f(p,X)-Y).ravel(); best=(r**2).sum()
for it in range(80):
    J=np.empty((r.size,p.size))
    for k in range(p.size):
        q=p.copy(); q[k]+=1e-5; J[:,k]=((f(q,X)-Y).ravel()-r)/1e-5
    A=J.T@J; b=J.T@r
    for _ in range(8):
        q=p-np.linalg.solve(A+lam*np.diag(np.diag(A)+1e-9),b); r2=(f(q,X)-Y).ravel(); s=(r2**2).sum()
        if s<best: gain=best-s; p,r,best,lam=q,r2,s,lam*.3; break
        lam*=4
    else: break
    if gain<1e-9: break
e=np.abs(f(p,XT)-YT)*255; print('G',G,'it',it,'mean',e.mean(),'max',e.max(),'95%',np.percentile(e.max(1),95),'grey',e[:128].max())
i=e.max(1).argmax(); print(XT[i],YT[i]*255,f(p,XT)[i]*255)
json.dump(p.tolist(),open(S+f'/fit-{G}.json','w'))
