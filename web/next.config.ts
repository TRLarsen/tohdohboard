import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  // Builds plain files into out/, which the TohdohBoard server serves.
  output: "export",
};

export default nextConfig;
