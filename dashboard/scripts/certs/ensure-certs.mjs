import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ensureCerts } from './pqcCertGenerator.mjs';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
ensureCerts(projectRoot);
