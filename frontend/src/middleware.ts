import { NextResponse } from "next/server";
import type { NextRequest } from "next/server";
import { randomBytes } from "crypto";

export function middleware(request: NextRequest) {
  const response = NextResponse.next();
  const nonce = randomBytes(32).toString("base64");

  const enforceCsp = process.env.CSP_MODE === "enforce";
  const headerName = enforceCsp
    ? "Content-Security-Policy"
    : "Content-Security-Policy-Report-Only";

  const apiUrl = process.env.NEXT_PUBLIC_API_URL || "http://localhost:3001";
  const wsUrl = process.env.NEXT_PUBLIC_WS_URL || "ws://localhost:3001";
  const reportUri = process.env.NEXT_PUBLIC_CSP_REPORT_URI || "/api/csp-report";

  const cspPolicy = `
    default-src 'self';
    script-src 'self' 'nonce-${nonce}' https://cdn.jsdelivr.net https://unpkg.com;
    style-src 'self' 'nonce-${nonce}' https://fonts.googleapis.com;
    font-src 'self' https://fonts.gstatic.com;
    img-src 'self' data: https: blob:;
    media-src 'self' blob:;
    connect-src 'self' ${apiUrl} ${wsUrl} https://*.sentry.io;
    frame-ancestors 'none';
    base-uri 'self';
    form-action 'self';
    upgrade-insecure-requests;
    report-uri ${reportUri};
  `
    .replace(/\s+/g, " ")
    .trim();

  response.headers.set(headerName, cspPolicy);

  return response;
}

export const config = {
  matcher: [
    {
      source: "/((?!_next/static|_next/image|favicon.ico).*)",
      missing: [
        { type: "header", key: "next-router-prefetch" },
        { type: "header", key: "purpose", value: "prefetch" },
      ],
    },
  ],
};
