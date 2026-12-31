"""Local evidence locations only. Never fetch, execute checkout code or publish."""
import argparse, json, re, subprocess
from pathlib import Path

def inspect(root, symbol, source, test, ref='HEAD'):
    if not re.fullmatch(r'[A-Za-z_][A-Za-z_0-9]{0,99}',symbol):
        raise ValueError('Expected a symbol')
    if not re.fullmatch(r'HEAD|[a-f0-9]{40}',ref):
        raise ValueError('Use HEAD or an exact SHA')
    def git(*args):
        return subprocess.check_output(['git','--no-pager','--no-replace-objects',
            '--literal-pathspecs','-C',str(root),*args],timeout=15)
    rev=git('rev-parse','--verify',ref+'^{commit}').decode().strip()
    report={'revision':rev,'testsRun':False}
    if source==test:
        raise ValueError('Choose distinct evidence files')
    for key,path in [('implementation',source),('test',test)]:
        if not re.fullmatch(r'[a-zA-Z0-9_./-]+',path) or path.startswith(('/','-')) or '..' in path.split('/'):
            raise ValueError('Invalid repository path')
        obj=rev+':'+path
        if git('cat-file','-t',obj).strip()!=b'blob' or int(git('cat-file','-s',obj))>2_000_000:
            raise ValueError('Expected a small tracked text file')
        lines=git('cat-file','blob',obj).decode().splitlines()
        matches=[i for i,s in enumerate(lines,1) if re.search(r'\b'+symbol+r'\b',s)]
        history=git('log','-3','--format=%H %cI',rev,'--',path).decode().splitlines()
        report[key]={'path':path,'lines':matches[:20],'history':history}
    report['missing']=[k for k in ('implementation','test') if not report[k]['lines'] or not report[k]['history']]
    return report

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('root',type=Path)
    for arg in ('symbol','source','test'):
        parser.add_argument(arg)
    parser.add_argument('--ref',default='HEAD')
    print(json.dumps(inspect(**vars(parser.parse_args())),indent=2))
