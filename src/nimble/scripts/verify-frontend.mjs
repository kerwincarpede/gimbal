import { spawn } from 'node:child_process';

function run(script) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [process.env.npm_execpath, 'run', script], {
      stdio: 'inherit',
    });
    child.once('error', (error) => {
      console.error(`Could not start npm run ${script}:`, error);
      resolve(1);
    });
    child.once('close', (code) => resolve(code ?? 1));
  });
}

const results = await Promise.all([run('lint'), run('build')]);
process.exitCode = results.find((code) => code !== 0) ?? 0;
