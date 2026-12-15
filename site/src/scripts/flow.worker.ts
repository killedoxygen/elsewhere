import { painter, type Strand } from './highlights';

self.onmessage = ({ data }: MessageEvent<{ surface: OffscreenCanvas; paths: Strand[] }>) => {
  const send = painter(data.surface, data.paths);
  self.onmessage = ({ data }) => send(data);
};
