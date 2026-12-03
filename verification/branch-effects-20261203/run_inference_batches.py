import os,subprocess,sys
names=subprocess.check_output(['cargo','test','--locked','--offline','--test','inference','--','--list'],env=os.environ,text=True,stderr=subprocess.DEVNULL)
tests=[x.split(': test')[0] for x in names.splitlines() if x.endswith(': test')]
start,end=map(int,sys.argv[1:3]); total=0
with open(f'verification/branch-effects-20261203/inference-{start}-{end}.log','w') as log:
 for name in tests[start:end]:
  try:
   r=subprocess.run(['cargo','test','--locked','--offline','--test','inference','--','--exact',name,'--test-threads=1'],env=os.environ,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=28)
  except subprocess.TimeoutExpired:
   log.write(f'TIMEOUT {name}\n');log.flush();print('TIMEOUT',name);sys.exit(124)
  if r.returncode:
   log.write(r.stdout+'\nFAIL '+name+'\n');log.flush();print('FAIL',name);sys.exit(r.returncode)
  log.write('PASS '+name+'\n');log.flush();total+=1
print('PASSED',start,end,total)
