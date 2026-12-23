import os, pathlib, subprocess, tempfile, json, re
root = pathlib.Path(tempfile.mkdtemp(prefix='tbis-phase1-refs-'))
def git(path, *args, data=None):
    p = subprocess.run(['git','-C',str(path),*args], input=data, text=True, capture_output=True)
    if p.returncode: raise RuntimeError(p.stderr)
    return p.stdout.strip()
remote=root/'remote.git'; local=root/'local'
subprocess.run(['git','init','--bare',str(remote)],check=True,capture_output=True)
subprocess.run(['git','init',str(local)],check=True,capture_output=True)
git(local,'config','user.name','Disposable verifier'); git(local,'config','user.email','verifier@example.invalid')
git(local,'remote','add','origin',str(remote))
tree=git(local,'mktree',data='')
def commit(message,parent=None):
    return git(local,'commit-tree',tree,*(['-p',parent] if parent else []),data=message+'\n')
a=commit('base'); b=commit('release',a); c=commit('concurrent production',a)
git(local,'update-ref','refs/heads/main',b); git(local,'symbolic-ref','HEAD','refs/heads/main')
# Seed objects in a local-only bare remote; no real refs or remotes are used.
git(local,'push','origin',f'{a}:refs/heads/prod',f'{c}:refs/heads/concurrent-fixture')
workflow=pathlib.Path('.github/workflows/release.yml').read_text()
command=re.search(r'^          (git push --atomic .*?)$',workflow,re.M).group(1)
results=[]
for name,version,branch,atomic,expected in [('success','fixture-success',a,True,0),('rejected','fixture-rejected',c,True,1),('unsupported','fixture-unsupported',a,False,1)]:
    git(remote,'update-ref','refs/heads/prod',branch)
    git(remote,'config','receive.advertiseAtomic',str(atomic).lower())
    git(local,'update-ref','refs/tags/v'+version,b)
    marker=root/(name+'.release-marker')
    # Model GitHub's default bash -e execution; gh is a local marker, never a release.
    script='gh() { touch "$MARKER"; }; '+command+'\ngh release create "v$VERSION"\n'
    p=subprocess.run(['/bin/bash','--noprofile','--norc','-e','-c',script],cwd=local,env={**os.environ,'VERSION':version,'MARKER':str(marker)},text=True,capture_output=True)
    tag=subprocess.run(['git','-C',str(remote),'rev-parse','--verify','refs/tags/v'+version],text=True,capture_output=True)
    observed=git(remote,'rev-parse','refs/heads/prod')
    if expected==0:
        assert p.returncode==0 and observed==b and tag.stdout.strip()==b and marker.exists()
    else:
        assert p.returncode!=0 and observed==branch and tag.returncode!=0 and not marker.exists()
    results.append({'case':name,'exit':p.returncode,'branch_correct':True,'tag_correct':True,'release_marker':marker.exists(),'stderr':p.stderr})
print(json.dumps({'directory':str(root),'exact_publication_command':command,'results':results},indent=2))
