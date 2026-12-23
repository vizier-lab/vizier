import type { Meta, StoryObj } from "@storybook/react-vite";
import { CertificateDetails } from "./CertificateDetails";

const A = "4F:9A:C2:18:6D:E0:33:A7:51:0B:9E:F4:2C:88:D1:6A:05:77:3E:B9:C4:12:FA:60:9D:28:4B:E3:A1:5C:7B:E1";
const B = "E4:A1:9F:A2:8A:A2:A0:F4:99:B4:FF:0A:12:FB:02:5C:AD:3D:CD:D0:23:63:A1:08:2C:1C:1E:FF:C0:79:37:97";

const meta = {
  title: "Components/Data display/CertificateDetails",
  component: CertificateDetails,
  parameters: {
    vizier: { id: "X127", replaces: null },
    docs: { description: { component: "A server certificate the system doesn't trust, for the person to decide on: who it names, who signed it, and its fingerprint in four lines." } },
  },
  args: { subject: "lab.example.com", issuer: "lab.example.com", selfSigned: true, notAfter: "2028-03-14", sha256: A },
  decorators: [(Story) => <div className="max-w-sm">{Story()}</div>],
} satisfies Meta<typeof CertificateDetails>;

export default meta;
type Story = StoryObj<typeof meta>;

export const SelfSigned: Story = {};

export const PrivateAuthority: Story = {
  args: { subject: "vizier.corp.internal", issuer: "Corp Internal CA", selfSigned: false },
};

/** The certificate changed since it was trusted: both fingerprints, the old one quieter. */
export const Changed: Story = {
  args: { sha256: B, previousSha256: A },
};
