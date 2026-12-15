//! Ships the app already connected to a database, so staff only have to sign in.
//!
//! Both values are PUBLIC by design: the key only lets an app knock on the door, and Row Level
//! Security decides what each signed-in person may see. NEVER put the service_role key here.
//! Leave both empty to make the app ask for them on first launch.

pub const URL: &str = "https://lspyvwpbgjaaopczlhpx.supabase.co";
pub const KEY: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZSIsInJlZiI6ImxzcHl2d3BiZ2phYW9wY3psaHB4Iiwicm9sZSI6ImFub24iLCJpYXQiOjE3OTMxODIwMDksImV4cCI6MjEwODc1ODAwOX0.SusCRAWt7cqE2H-oIH0W0Y7C3l3FgjIgmIQBNPhk67c";

/// Projects that no longer exist. An address typed into version 1 is kept, unless it is one of these.
pub const CLOSED: [&str; 1] = ["plmanmiblxqoioxsnqqs.supabase.co"];

/// The name on screen. The logo shows the second half in red.
pub const NAME: &str = "OmniTill";
pub const LOGO: (&str, &str) = ("OMNI", "TILL");
