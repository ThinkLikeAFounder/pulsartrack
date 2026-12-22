import type { Metadata } from "next";
import { Geist, Geist_Mono, Instrument_Serif } from "next/font/google";
import { headers } from "next/headers";
import "./globals.css";
import { Providers } from "@/components/providers";
import { Header } from "@/components/header";
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { getSiteUrl } from "@/lib/site-url";

const geistSans = Geist({
  variable: "--font-geist-sans",
  subsets: ["latin"],
});

const geistMono = Geist_Mono({
  variable: "--font-geist-mono",
  subsets: ["latin"],
});

// Editorial display serif for the landing page's celestial headlines.
const instrumentSerif = Instrument_Serif({
  variable: "--font-instrument",
  weight: "400",
  style: ["normal", "italic"],
  subsets: ["latin"],
});

// Render every route per request so proxy.ts can attach its CSP nonce to
// Next.js bootstrap scripts (required before CSP_MODE=enforce).
export const dynamic = "force-dynamic";

export const metadata: Metadata = {
  metadataBase: getSiteUrl(),
  title: {
    default: "PulsarTrack - Decentralized Ad Tracking on Stellar",
    template: "%s | PulsarTrack"
  },
  description: "Privacy-preserving, blockchain-powered advertising platform on the Stellar network. Real-time bidding, on-chain reputation, and instant XLM settlements.",
  keywords: ["Stellar", "Blockchain", "Ad Tracking", "RTB", "DeFi", "Privacy-preserving", "Soroban"],
  authors: [{ name: "PulsarTrack Team" }],
  openGraph: {
    type: "website",
    locale: "en_US",
    url: "/",
    siteName: "PulsarTrack",
    title: "PulsarTrack - Decentralized Ad Tracking on Stellar",
    description: "Privacy-preserving, blockchain-powered advertising platform on the Stellar network.",
    images: [
      {
        url: "/og-image.png",
        width: 1200,
        height: 630,
        alt: "PulsarTrack - Decentralized Ad Tracking on Stellar",
      },
    ],
  },
  twitter: {
    card: "summary_large_image",
    title: "PulsarTrack - Decentralized Ad Tracking on Stellar",
    description: "Privacy-preserving, blockchain-powered advertising platform on the Stellar network.",
    images: ["/og-image.png"],
    creator: "@pulsartrack",
  },
  robots: {
    index: true,
    follow: true,
  },
};


export default async function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  // Read the nonce forwarded by middleware (via request headers) so that any
  // inline <script nonce={nonce}> tags in this layout are allowed by the CSP.
  // Next.js also reads the nonce from request headers automatically and adds it
  // to its own bootstrap/hydration scripts.
  const nonce = (await headers()).get("X-Nonce") ?? undefined;

  return (
    <html lang="en" suppressHydrationWarning>
      <body
        className={`${geistSans.variable} ${geistMono.variable} ${instrumentSerif.variable} antialiased bg-gray-50 dark:bg-gray-950`}
        // Pass the nonce as a data attribute so client components can read it
        // when they need to create inline scripts (e.g. third-party embeds).
        data-nonce={nonce}
      >
        <Providers>
          <Header />
          <ErrorBoundary>
            <main className="min-h-screen">
              {children}
            </main>
          </ErrorBoundary>
        </Providers>
      </body>
    </html>
  );
}
