import * as Cloudflare from "@alchemy.run/cloudflare";
import * as Alchemy from "alchemy";
import * as Effect from "effect/Effect";

export default Alchemy.Stack(
  "RuneRingSite",
  {
    providers: Cloudflare.providers(),
    state: Cloudflare.state(),
  },
  Effect.gen(function* () {
    const site = yield* Cloudflare.Website.Vite("Website", {
      domain: "ring.ar7al.dev",
      assets: {
        notFoundHandling: "single-page-application",
      },
      memo: {
        include: [
          "src/**",
          "public/**",
          "index.html",
          "package.json",
          "vite.config.ts",
        ],
      },
    });

    return {
      url: site.url,
    };
  }),
);
